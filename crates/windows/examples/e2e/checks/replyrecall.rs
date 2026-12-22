use std::time::{Duration, Instant};

use pith_core::{
    Action, AppText, Attribution, CompletionRequest, Glimpse, Primer, Recalled, Setting,
    build_reply, estimate_tokens,
};
use pith_windows::{Inbound, KeyAction, UiEvent};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, LB_ADDSTRING, LB_RESETCONTENT, SendMessageW,
};
use windows::core::w;

use super::storage::confirm;
use crate::common::wide;
use crate::harness::actions::is_request;
use crate::harness::fixtures::rig_config;
use crate::harness::rig::Rig;
use crate::harness::window::Field;

pub(crate) const REPLY_MESSAGE: &str =
    "Hi, can you ask your manager Priya about the offsite kickoff time and room?";
const OTHER_MESSAGE: &str = "Are you free for lunch on Saturday?";
const ABOUT: &str = "My manager is Priya Nair\nI live in Bengaluru";
const RECENT_TEXT: &str =
    "Offsite kickoff on Thursday 14 March at 3 pm in Room B with the whole team.";
const MEMORY_TEXT: &str =
    "Priya will ask her manager about the offsite kickoff time and room before Friday.";
const LEAD: &str = "My reply to this message:";
const ASK_ATTEMPTS: usize = 3;
const ASK_WAIT: Duration = Duration::from_secs(4);

struct Reply {
    request: CompletionRequest,
    label: Option<String>,
    shown: bool,
}

fn set_message(field: Field, text: &str) {
    let list = unsafe {
        FindWindowExW(Some(HWND(field.host as _)), None, w!("LISTBOX"), None).expect("thread list")
    };
    let text = wide(text);
    unsafe {
        SendMessageW(list, LB_RESETCONTENT, None, None);
        SendMessageW(
            list,
            LB_ADDSTRING,
            None,
            Some(LPARAM(text.as_ptr() as isize)),
        );
    }
}

fn open_thread(rig: &mut Rig, message: &str) {
    set_message(rig.thread, message);
    rig.fresh(rig.a, "");
    rig.fresh(rig.thread, "");
}

fn ask(rig: &Rig, text: &str) -> Option<Reply> {
    ask_stopped(rig, text, pith_core::StopReason::Sentence)
}

fn ask_stopped(rig: &Rig, text: &str, stop: pith_core::StopReason) -> Option<Reply> {
    let (action, _) = (0..ASK_ATTEMPTS).find_map(|_| {
        rig.key(KeyAction::Trigger);
        rig.wait_for(ASK_WAIT, is_request)
    })?;
    let Action::StartCompletion {
        generation,
        request,
    } = action
    else {
        return None;
    };
    let mut label = None;
    let mut shown = false;
    rig.inbox.post(Inbound::Done(
        generation,
        Ok(pith_core::Completion {
            text: text.to_string(),
            mean_logprob: Some(-0.1),
            first_word_logprob: Some(-0.1),
            tokens: text.split_whitespace().count(),
            prompt_tokens_evaluated: 0,
            stop,
        }),
    ));
    if !text.is_empty() {
        let seen = rig.wait_for(Duration::from_secs(5), |a| matches!(a, Action::Show { .. }));
        if let Some((Action::Show { source, .. }, _)) = seen {
            shown = true;
            label = source.map(|source| source.label);
        }
    }
    rig.key(KeyAction::Dismiss);
    rig.settle(Duration::from_millis(400));
    Some(Reply {
        request,
        label,
        shown,
    })
}

fn prompt(reply: &Option<Reply>) -> &str {
    reply.as_ref().map_or("", |reply| &reply.request.prompt)
}

fn glimpse(app: &str, title: &str, text: &str) -> Inbound {
    Inbound::Seen(Glimpse {
        app: app.to_string(),
        title: title.to_string(),
        text: text.to_string(),
        at: Instant::now(),
        window: 0,
    })
}

fn plain_prompt(rig: &mut Rig) -> String {
    rig.read(rig.a);
    let snapshot = rig.read(rig.thread);
    snapshot
        .map(|snapshot| {
            build_reply(
                &snapshot,
                &rig_config(),
                &Primer::default(),
                &Recalled::default(),
            )
            .prompt
        })
        .unwrap_or_default()
}

pub(crate) fn reply_uses_recall(rig: &mut Rig) {
    let thread = rig.thread;
    open_thread(rig, REPLY_MESSAGE);
    let snapshot = rig.read(thread);
    rig.check(
        "reply recall: the reader finds the message above the box",
        snapshot.as_ref().is_some_and(|s| s.nearby.has_message()),
        format!("{:?}", snapshot.map(|s| s.nearby)),
    );
    let app = rig.read(thread).map(|s| s.app).unwrap_or_default();
    let plain = plain_prompt(rig);
    let none = ask(rig, "");
    rig.check(
        "reply recall: with nothing kept, the reply prompt is the same as before",
        !plain.is_empty() && prompt(&none) == plain && plain.contains(LEAD),
        format!("{plain:?} / {:?}", prompt(&none)),
    );
    about(rig, &plain);
    checks(rig);
    recent(rig, &plain);
    memory(rig, &app, &plain);
    gates(rig, &app);
    scopes(rig, &app);
    rig.apply(Setting::AboutYou(false));
    rig.apply(Setting::RecentWork(false));
    rig.apply(Setting::LongMemory(false));
    rig.use_field(rig.a);
}

fn about(rig: &mut Rig, plain: &str) {
    rig.apply(Setting::AboutYou(true));
    rig.inbox
        .post(Inbound::Ui(UiEvent::SaveAbout(ABOUT.to_string())));
    rig.settle(Duration::from_millis(600));
    open_thread(rig, REPLY_MESSAGE);
    let used = ask(rig, "Sure, I will ask Priya Nair tomorrow.");
    rig.check(
        "reply recall about: a matching About you fact is in the reply prompt, others are not",
        prompt(&used).contains("My manager is Priya Nair")
            && !prompt(&used).contains("Bengaluru")
            && prompt(&used).contains(LEAD),
        format!("{:?}", prompt(&used)),
    );
    rig.check(
        "reply recall about: a reply that uses a detail the message did not hold names About you",
        used.as_ref()
            .and_then(|reply| reply.label.as_deref())
            .is_some_and(|label| label == "from About you"),
        format!("{:?}", used.map(|reply| reply.label)),
    );
    let repeated = ask(rig, "Sure, I will ask Priya tomorrow.");
    rig.check(
        "reply recall about: a reply that only repeats the message is labelled a draft",
        repeated.as_ref().is_some_and(|reply| {
            reply.label.as_deref() == Some(Attribution::draft().label.as_str())
        }),
        format!("{:?}", repeated.map(|reply| reply.label)),
    );
    open_thread(rig, OTHER_MESSAGE);
    let other = plain_prompt(rig);
    let unrelated = ask(rig, "");
    rig.check(
        "reply recall about: an unrelated message recalls nothing",
        !prompt(&unrelated).contains("Priya") && prompt(&unrelated) == other,
        format!("{:?}", prompt(&unrelated)),
    );
    rig.apply(Setting::AboutYou(false));
    open_thread(rig, REPLY_MESSAGE);
    let off = ask(rig, "");
    rig.check(
        "reply recall about: with the About you switch off the fact is not used",
        !prompt(&off).contains("Priya Nair") && prompt(&off) == plain,
        format!("{:?}", prompt(&off)),
    );
}

fn checks(rig: &mut Rig) {
    open_thread(rig, REPLY_MESSAGE);
    let good = ask(rig, "Sure, I will ask Priya tomorrow.");
    let rows = [
        (
            "a [placeholder] in the reply",
            "Dear [Name], I will ask Priya tomorrow.",
            pith_core::StopReason::Sentence,
        ),
        (
            "a sentence cut off at the length limit",
            "Sure, I will ask Priya about the kickoff and then",
            pith_core::StopReason::MaxTokens,
        ),
        (
            "a looped sentence",
            "I will ask Priya tomorrow. I will ask Priya tomorrow.",
            pith_core::StopReason::Sentence,
        ),
        (
            "a time the message and notes never gave",
            "The kickoff is at 7:45 pm in Room Z.",
            pith_core::StopReason::Sentence,
        ),
    ];
    rig.check(
        "reply checks: a plain good reply is still shown",
        good.as_ref().is_some_and(|reply| reply.shown),
        format!("{:?}", good.map(|reply| reply.shown)),
    );
    for (name, text, stop) in rows {
        open_thread(rig, REPLY_MESSAGE);
        let reply = ask_stopped(rig, text, stop);
        rig.check(
            &format!("reply checks: {name} is not shown"),
            reply.as_ref().is_some_and(|reply| !reply.shown),
            format!("{text:?} / {:?}", reply.map(|reply| reply.shown)),
        );
    }
}

fn recent(rig: &mut Rig, plain: &str) {
    rig.apply(Setting::RecentWork(true));
    rig.inbox
        .post(glimpse("chrome", "Calendar - Google Chrome", RECENT_TEXT));
    rig.settle(Duration::from_millis(600));
    open_thread(rig, REPLY_MESSAGE);
    let used = ask(rig, "Thursday 14 March at 3 pm works for me.");
    rig.check(
        "reply recall recent: matching Recent work is in the reply prompt",
        prompt(&used).contains("Thursday 14 March") && prompt(&used).contains(LEAD),
        format!("{:?}", prompt(&used)),
    );
    rig.check(
        "reply recall recent: the label names the window it came from",
        used.as_ref()
            .and_then(|reply| reply.label.as_deref())
            .is_some_and(|label| label.starts_with("from ") && label.contains("Calendar")),
        format!("{:?}", used.map(|reply| reply.label)),
    );
    rig.apply(Setting::RecentWork(false));
    open_thread(rig, REPLY_MESSAGE);
    let off = ask(rig, "");
    rig.check(
        "reply recall recent: with the Recent work switch off nothing is used or kept",
        !prompt(&off).contains("Thursday 14 March") && prompt(&off) == plain,
        format!("{:?}", prompt(&off)),
    );
}

fn memory(rig: &mut Rig, app: &str, plain: &str) {
    rig.apply(Setting::LongMemory(true));
    rig.inbox.post(glimpse("slack", "Team", MEMORY_TEXT));
    rig.settle(Duration::from_millis(1500));
    open_thread(rig, REPLY_MESSAGE);
    let used = ask(rig, "");
    rig.check(
        "reply recall memory: a matching Memory sentence is in the reply prompt",
        prompt(&used).contains("Priya will ask her manager") && prompt(&used).contains(LEAD),
        format!("{:?}", prompt(&used)),
    );
    rig.apply(Setting::MemoryUnuse(app.to_string()));
    open_thread(rig, REPLY_MESSAGE);
    let unused = ask(rig, "");
    rig.check(
        "reply recall memory: an app turned off for Memory gets no sentence",
        !prompt(&unused).contains("Priya will ask her manager") && prompt(&unused) == plain,
        format!("{:?}", prompt(&unused)),
    );
    rig.apply(Setting::MemoryReuse(app.to_string()));
    rig.apply(Setting::LongMemory(false));
    open_thread(rig, REPLY_MESSAGE);
    let off = ask(rig, "");
    rig.check(
        "reply recall memory: with the Memory switch off nothing is used",
        !prompt(&off).contains("Priya will ask her manager") && prompt(&off) == plain,
        format!("{:?}", prompt(&off)),
    );
}

fn recalled(rig: &mut Rig, needle: &str) -> bool {
    open_thread(rig, REPLY_MESSAGE);
    prompt(&ask(rig, "")).contains(needle)
}

fn expect_recalled(rig: &mut Rig, name: &str, wanted: bool) {
    let used = recalled(rig, "Thursday 14 March");
    rig.check(name, used == wanted, format!("used: {used}"));
}

fn start_empty(rig: &mut Rig) {
    let answered = confirm(rig, UiEvent::ForgetAllMemory, w!("Forget my memory"));
    rig.check(
        "reply recall scopes: Forget all memory asks first and is answered",
        answered,
        String::new(),
    );
    rig.apply(Setting::RecentWork(false));
    rig.apply(Setting::RecentWork(true));
}

fn scopes(rig: &mut Rig, app: &str) {
    rig.apply(Setting::LongMemory(true));
    start_empty(rig);
    let window = "Calendar - Google Chrome";
    let seen = |rig: &mut Rig, title: &str| {
        rig.inbox.post(glimpse("chrome", title, RECENT_TEXT));
        rig.settle(Duration::from_millis(900));
    };
    seen(rig, window);
    expect_recalled(
        rig,
        "reply recall scopes: control, a window kept in both Recent work and Memory is used",
        true,
    );
    start_empty(rig);
    for title in [
        "Kalender - Google Chrome (anonym)",
        "Calendrier - Google Chrome (Navigation priv\u{e9}e)",
        "Calendario - Google Chrome (inc\u{f3}gnito)",
        "\u{65e5}\u{7a0b} - Google Chrome\u{ff08}\u{30b7}\u{30fc}\u{30af}\u{30ec}\u{30c3}\u{30c8} \u{30e2}\u{30fc}\u{30c9}\u{ff09}",
        "Anmelden \u{2013} Kalender",
        "passwords.txt - Notepad",
    ] {
        seen(rig, title);
        expect_recalled(
            rig,
            &format!("reply recall scopes: a private or sign-in window is not read: {title}"),
            false,
        );
    }
    rig.apply(Setting::HideTitle("payroll".to_string()));
    seen(rig, "Payroll March - Google Chrome");
    expect_recalled(
        rig,
        "reply recall scopes: a window with a word from the private list is not read",
        false,
    );
    rig.apply(Setting::ShowTitle("PAYROLL".to_string()));
    seen(rig, "Payroll March - Google Chrome");
    expect_recalled(
        rig,
        "reply recall scopes: removing the word, in any case, reads the window again",
        true,
    );
    rig.apply(Setting::AppText("chrome".to_string(), AppText::NotKept));
    expect_recalled(
        rig,
        "reply recall scopes: Not kept forgets what was kept from the app at once",
        false,
    );
    seen(rig, window);
    expect_recalled(
        rig,
        "reply recall scopes: Not kept keeps nothing new from the app",
        false,
    );
    rig.apply(Setting::AppText("chrome".to_string(), AppText::Normal));
    seen(rig, window);
    rig.apply(Setting::AppText(app.to_string(), AppText::Private));
    expect_recalled(
        rig,
        "reply recall scopes: a Private app gets nothing kept from other apps",
        false,
    );
    rig.apply(Setting::AppText(app.to_string(), AppText::Normal));
    expect_recalled(
        rig,
        "reply recall scopes: back to Normal, the app uses what was kept again",
        true,
    );
    rig.inbox
        .post(Inbound::Ui(UiEvent::ForgetMemory(RECENT_TEXT.to_string())));
    rig.settle(Duration::from_millis(600));
    expect_recalled(
        rig,
        "reply recall scopes: a forgotten line leaves Recent work at once",
        false,
    );
    seen(rig, window);
    expect_recalled(
        rig,
        "reply recall scopes: a forgotten line does not come back from the same window",
        false,
    );
    rig.apply(Setting::RecentWork(false));
    rig.apply(Setting::LongMemory(false));
}

fn gates(rig: &mut Rig, app: &str) {
    rig.apply(Setting::AboutYou(true));
    rig.apply(Setting::RecentWork(true));
    rig.inbox
        .post(Inbound::Ui(UiEvent::SaveAbout(ABOUT.to_string())));
    rig.inbox
        .post(glimpse("chrome", "Calendar - Google Chrome", RECENT_TEXT));
    rig.settle(Duration::from_millis(600));
    open_thread(rig, REPLY_MESSAGE);
    let all = ask(rig, "");
    let config = rig_config();
    let tokens = estimate_tokens(prompt(&all)) + all.as_ref().map_or(0, |r| r.request.max_tokens);
    rig.check(
        "reply recall caps: with every source on the prompt and the reply still fit the context",
        prompt(&all).contains("Priya Nair")
            && prompt(&all).contains("Thursday 14 March")
            && tokens <= config.context_tokens as usize,
        format!("{tokens} of {} tokens", config.context_tokens),
    );
    rig.apply(Setting::Block(app.to_string()));
    open_thread(rig, REPLY_MESSAGE);
    let blocked = ask(rig, "");
    rig.check(
        "reply recall blocked: a blocked app gets no reply request at all",
        blocked.is_none(),
        format!("{:?}", blocked.map(|reply| reply.request.prompt)),
    );
    rig.apply(Setting::Unblock(app.to_string()));
}
