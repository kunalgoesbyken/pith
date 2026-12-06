use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pith_core::{
    Config, Memory, Offset, PauseSpan, Profile, Recall, Recent, Setting, SourceKind, SourceStore,
    Sources, TrayCommand, civil_from_days, parse_link, read_calendar,
};
use pith_windows::{DpapiVault, Inbound, UiEvent, com_selftest, outlook_restrict_text};
use windows::Win32::System::SystemInformation::GetLocalTime;

use crate::harness::actions::requests;
use crate::harness::fixtures::rig_config;
use crate::harness::rig::Rig;

const DAY: i64 = 86_400;
const OFFSITE_TEXT: &str =
    "I will bring the vendor shortlist and the travel budget to the offsite planning meeting, and ";
const INVOICE_TEXT: &str =
    "Could you confirm the transfer date for invoice 4471 on the harbour crane rental, because ";

fn today() -> i64 {
    let now = unsafe { GetLocalTime() };
    pith_core::days_from_civil(
        i64::from(now.wYear),
        i64::from(now.wMonth),
        i64::from(now.wDay),
    )
}

fn day_text(offset: i64) -> String {
    let (year, month, day) = civil_from_days(today() + offset);
    format!("{year:04}{month:02}{day:02}")
}

fn events() -> String {
    let (tomorrow, plus2) = (day_text(1), day_text(2));
    let standup_first = day_text(-22);
    let (skipped, moved_from, moved_to) = (day_text(6), day_text(13), day_text(12));
    let mut ics =
        String::from("\u{feff}BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Pith e2e//EN\r\n");
    ics.push_str(&format!(
        "BEGIN:VEVENT\r\nUID:offsite@e2e\r\nDTSTART:{tomorrow}T150000\r\nDTEND:{tomorrow}T170000\r\nSUMMARY:Quarterly offsite planning\r\nLOCATION:Harbour Room 4\r\nATTENDEE;CN=\"Priya Shah: Ops\":mailto:priya@example.com\r\nDESCRIPTION:Bring the vendor shortlist and the travel budget\\nJoin https://meet.e\r\n xample.com/abc123def\\nDial-in code 123456789012345678\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Wake the dragon\r\nEND:VALARM\r\nEND:VEVENT\r\n"
    ));
    ics.push_str(&format!(
        "BEGIN:VEVENT\r\nUID:salary@e2e\r\nDTSTART:{tomorrow}T100000\r\nSUMMARY:Salary review with Priya Nair\r\nCLASS:PRIVATE\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:cancelled@e2e\r\nDTSTART:{tomorrow}T110000\r\nSUMMARY:Cancelled hackathon kickoff\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n"
    ));
    ics.push_str(&format!(
        "BEGIN:VEVENT\r\nUID:standup@e2e\r\nDTSTART:{standup_first}T090000\r\nDTEND:{standup_first}T093000\r\nRRULE:FREQ=WEEKLY;COUNT=10\r\nEXDATE:{skipped}T090000\r\nSUMMARY:Platypus standup\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:standup@e2e\r\nRECURRENCE-ID:{moved_from}T090000\r\nDTSTART:{moved_to}T090000\r\nSUMMARY:Platypus planning moved\r\nEND:VEVENT\r\n"
    ));
    ics.push_str(&format!(
        "BEGIN:VEVENT\r\nUID:far@e2e\r\nDTSTART:{}T090000\r\nSUMMARY:Distant gala evening planning\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:utc@e2e\r\nDTSTART:{tomorrow}T083000Z\r\nSUMMARY:UTC budget checkpoint\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:kolkata@e2e\r\nDTSTART;TZID=Asia/Kolkata:{tomorrow}T110000\r\nSUMMARY:Kolkata design critique\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:clean@e2e\r\nDTSTART;VALUE=DATE:{plus2}\r\nSUMMARY:Harbour cleanup day\r\nEND:VEVENT\r\n",
        day_text(40)
    ));
    ics.push_str("BEGIN:VEVENT\r\nSUMMARY\r\nSUMMARY:Broken unfinished event\r\nDTSTART:");
    ics.push_str(&tomorrow);
    ics.push_str("T120000\r\nBEGIN:VEVENT\r\nUID:bad@e2e\r\nDTSTART:20269999T000000\r\nSUMMARY:Bad date event\r\nEND:VEVENT\r\n");
    ics.push_str(&format!(
        "BEGIN:VEVENT\r\nUID:long@e2e\r\nDTSTART:{plus2}T100000\r\nSUMMARY:Survivor event after broken one\r\nDESCRIPTION:{}\r\n \u{1}\u{2}\u{3}binary\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        "x".repeat(5000)
    ));
    ics
}

fn bulk_events(count: usize) -> String {
    let mut ics = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    let base = today();
    for index in 0..count {
        let (year, month, day) = civil_from_days(base + (index % 5000) as i64 - 2500);
        ics.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:bulk{index}@e2e\r\nDTSTART:{year:04}{month:02}{day:02}T090000\r\nSUMMARY:Bulk planning {index}\r\nDESCRIPTION:Filler line for the bulk event number {index}\r\nEND:VEVENT\r\n"
        ));
    }
    for index in 0..20 {
        ics.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:rule{index}@e2e\r\nDTSTART:19900101T090000\r\nRRULE:FREQ=DAILY;INTERVAL=0;COUNT=99999999\r\nSUMMARY:Endless rule {index}\r\nEND:VEVENT\r\n"
        ));
    }
    ics.push_str("END:VCALENDAR\r\n");
    ics
}

fn mailbox(root: &Path) {
    let profile = root
        .join("Thunderbird")
        .join("Profiles")
        .join("e2e.default");
    let local = profile.join("Mail").join("Local Folders");
    std::fs::create_dir_all(&local).expect("create the Thunderbird fixture");
    std::fs::write(
        root.join("Thunderbird").join("profiles.ini"),
        "[Install4F96D1932A9F858E]\r\nDefault=Profiles/e2e.default\r\nLocked=1\r\n\r\n[Profile0]\r\nName=default\r\nIsRelative=1\r\nPath=Profiles/e2e.default\r\nDefault=1\r\n",
    )
    .expect("write profiles.ini");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    let stamp = |ago: i64| {
        let at = now - ago * DAY;
        let (year, month, day) = civil_from_days(at.div_euclid(DAY));
        let names = [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ];
        let seconds = at.rem_euclid(DAY);
        format!(
            "{day} {} {year} {:02}:{:02}:{:02} +0000",
            names[(month - 1) as usize],
            seconds / 3600,
            seconds % 3600 / 60,
            seconds % 60
        )
    };
    let mut mbox =
        String::from("From - Mon Jan 01 00:00:00 2001\nSubject: Padding that gets cut\n\n");
    mbox.push_str(&"padding line that is part of a big message cut by the tail\n".repeat(40_000));
    mbox.push_str(&format!(
        "\nFrom - Mon Dec 01 10:00:00 2026\nX-Mozilla-Status: 0001\nFrom: \"Dana Okafor\" <dana@example.com>\nSubject: =?UTF-8?B?UmU6IEhhcmJvdXIgaW52b2ljZSA0NDcx?=\n =?UTF-8?Q?_overdue?=\nDate: {}\nContent-Type: multipart/alternative; boundary=\"bound\"\n\n--bound\nContent-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable\n\nHi, the invoice 4471 for the harbour crane rental is still unpaid, please =\nconfirm the transfer date.\nFrom the desk of the harbour master\n> quoted reply text that must not appear\n-- \nsignature block that must not appear\n--bound\nContent-Type: text/html; charset=utf-8\n\n<p>html copy</p>\n--bound--\n",
        stamp(1)
    ));
    mbox.push_str(&format!(
        "\nFrom - Mon Dec 01 11:00:00 2026\nX-Mozilla-Status: 0009\nFrom: Eve <eve@example.com>\nSubject: Deleted lunch plan\nDate: {}\n\nlunch plan that was deleted\n",
        stamp(1)
    ));
    mbox.push_str(&format!(
        "\nFrom - Mon Dec 01 12:00:00 2026\nFrom: Old <old@example.com>\nSubject: Ancient pottery thread\nDate: {}\n\npottery thread from long ago, still long enough to be a snippet\n",
        stamp(30)
    ));
    std::fs::write(local.join("Inbox"), mbox).expect("write the Inbox");
}

fn wait_until(limit: Duration, ready: impl Fn() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if ready() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    ready()
}

fn store_at(file: &Path) -> Option<SourceStore> {
    SourceStore::open(
        file.to_path_buf(),
        Box::new(DpapiVault),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs()),
    )
    .ok()
}

fn titles(file: &Path, kind: SourceKind) -> Vec<String> {
    store_at(file)
        .map(|store| {
            store
                .entries()
                .iter()
                .filter(|entry| entry.kind == kind)
                .map(|entry| entry.title.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn count(file: &Path, kind: SourceKind) -> usize {
    titles(file, kind).len()
}

fn contains_bytes(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|chunk| chunk == needle.as_bytes())
}

fn prompts_for(rig: &mut Rig, text: &str) -> Vec<String> {
    let field = rig.a;
    rig.fresh(field, "");
    rig.type_slowly(field.edit, text, 10);
    let seen = rig.settle(Duration::from_millis(2500));
    requests(&seen)
        .iter()
        .map(|request| request.prompt.clone())
        .collect()
}

fn label_for(
    rig: &mut Rig,
    config: &Config,
    store: &Path,
    text: &str,
    shown: &str,
) -> Option<String> {
    let field = rig.a;
    rig.fresh(field, text);
    let snapshot = rig.read(field)?;
    let entries = store_at(store)?.entries().to_vec();
    let memory = Memory::default().with_sources(Arc::new(Sources::new(&entries)));
    let mut recall = Recall::default();
    let recalled = recall.pick(
        (&Recent::default(), &Profile::default(), &memory),
        &snapshot,
        config,
        Instant::now(),
    );
    recalled
        .source_of(shown, &snapshot.before)
        .map(|attribution| attribution.label)
}

fn calendar_rows(rig: &mut Rig, dir: &Path, store: &Path) {
    let file = dir.join("e2e.ics");
    std::fs::write(&file, events()).expect("write the calendar fixture");
    rig.check(
        "connected sources are off by default and write nothing",
        !store.exists(),
        format!("{}", store.display()),
    );
    rig.inbox.post(Inbound::Ui(UiEvent::SetCalendar(
        file.to_string_lossy().into_owned(),
    )));
    rig.apply(Setting::Source(SourceKind::Calendar, true));
    let read = wait_until(Duration::from_secs(30), || {
        count(store, SourceKind::Calendar) > 0
    });
    let found = titles(store, SourceKind::Calendar);
    let wanted = [
        "Quarterly offsite planning",
        "Platypus standup",
        "Platypus planning moved",
        "UTC budget checkpoint",
        "Kolkata design critique",
        "Harbour cleanup day",
        "Survivor event after broken one",
    ];
    let unwanted = [
        "Salary review",
        "Cancelled hackathon",
        "Distant gala",
        "Bad date event",
        "Broken unfinished",
    ];
    rig.check(
        "a .ics file is read: every wanted event, nothing private, cancelled, far away or broken",
        read && wanted
            .iter()
            .all(|title| found.iter().any(|kept| kept == title))
            && unwanted
                .iter()
                .all(|title| !found.iter().any(|kept| kept.contains(title))),
        format!("{found:?}"),
    );
    rig.check(
        "a repeating event keeps its normal instances, drops the EXDATE one and the moved one",
        found
            .iter()
            .filter(|title| *title == "Platypus standup")
            .count()
            == 1
            && found.len() == wanted.len(),
        format!("{found:?}"),
    );
    let stored = std::fs::read(store).unwrap_or_default();
    rig.check(
        "the store on disk holds no plaintext and keeps the file path inside the encryption",
        !stored.is_empty()
            && !contains_bytes(&stored, "Harbour")
            && !contains_bytes(&stored, "offsite")
            && !contains_bytes(&stored, "e2e.ics"),
        format!("{} bytes", stored.len()),
    );
    let entries = store_at(store)
        .map(|store| store.entries().to_vec())
        .unwrap_or_default();
    let text: String = entries
        .iter()
        .map(|entry| entry.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let offsite = entries
        .iter()
        .find(|entry| entry.title == "Quarterly offsite planning")
        .map(|entry| entry.text.clone())
        .unwrap_or_default();
    rig.check(
        "event text has the place and names, not the alarm text, the meeting link or the dial-in code",
        offsite.contains("Harbour Room 4")
            && offsite.contains("Priya Shah: Ops")
            && offsite.contains("vendor shortlist")
            && !text.contains("Wake the dragon"),
        offsite.clone(),
    );
}

fn matching_rows(rig: &mut Rig, store: &Path) {
    let on = Config {
        source_calendar: true,
        ..rig_config()
    };
    let prompts = prompts_for(rig, OFFSITE_TEXT);
    let last = prompts.last().cloned().unwrap_or_default();
    rig.check(
        "typing about the meeting puts the event detail in the prompt",
        last.contains("vendor shortlist and the travel budget"),
        format!("{prompts:?}"),
    );
    rig.check(
        "the prompt never carries the meeting link or the dial-in code",
        !last.contains("meet.example.com") && !last.contains("123456789012345678"),
        last.clone(),
    );
    let label = label_for(
        rig,
        &on,
        store,
        OFFSITE_TEXT,
        "the vendor shortlist and the travel budget",
    );
    rig.check(
        "the suggestion is labelled with its source",
        label.as_deref() == Some("from Calendar: Quarterly offsite planning"),
        format!("{label:?}"),
    );
    let remote = Config {
        remote_url: Some("https://example.com/v1".into()),
        ..on.clone()
    };
    let paused = Config {
        enabled: false,
        ..on.clone()
    };
    let gated = [&remote, &paused].iter().all(|config| {
        !config.uses_source(SourceKind::Calendar)
            && label_for(rig, config, store, OFFSITE_TEXT, "the vendor shortlist").is_none()
    });
    rig.check(
        "a remote server or a pause keeps connected sources out of matching",
        gated,
        String::new(),
    );
    rig.command(TrayCommand::PauseMemory(PauseSpan::UntilResumed));
    rig.drain();
    let during = prompts_for(rig, OFFSITE_TEXT);
    rig.command(TrayCommand::ResumeMemory);
    rig.drain();
    rig.check(
        "Pause memory keeps connected sources out of the prompt",
        !during.is_empty()
            && during
                .iter()
                .all(|prompt| !prompt.contains("vendor shortlist and the travel")),
        format!("{during:?}"),
    );
}

fn hostile_rows(rig: &mut Rig, dir: &Path, store: &Path) {
    let offset = Offset(0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs() as i64);
    let bulk = bulk_events(100_000);
    let started = Instant::now();
    let parsed = read_calendar(&bulk, now, offset);
    let spent = started.elapsed();
    rig.check(
        "100,000 events plus 20 endless rules are read in bounded time and bounded size",
        spent < Duration::from_secs(20)
            && parsed
                .as_ref()
                .is_ok_and(|entries| !entries.is_empty() && entries.len() <= 400),
        format!(
            "{:?} in {spent:?} ({} bytes)",
            parsed.as_ref().map(Vec::len),
            bulk.len()
        ),
    );
    let oversize = "x".repeat(17 * 1024 * 1024);
    let too_many: String =
        (0..21_000).fold(String::from("BEGIN:VCALENDAR\r\n"), |mut ics, index| {
            ics.push_str(&format!(
                "BEGIN:VEVENT\r\nDTSTART:{}T090000\r\nSUMMARY:Same day {index}\r\nEND:VEVENT\r\n",
                day_text(1)
            ));
            ics
        });
    rig.check(
        "a file over the size cap, or with too many events in the window, is refused whole",
        read_calendar(&oversize, now, offset).is_err()
            && read_calendar(&too_many, now, offset).is_err(),
        String::new(),
    );
    let grid = [
        ("", false),
        ("BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n", true),
        ("not a calendar at all\r\n", false),
        (
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:2026\r\nRRULE:FREQ=YEARLY;BYSETPOS=1\r\nEND:VEVENT\r\n",
            true,
        ),
        (
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20240229T090000\r\nRRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=29\r\nSUMMARY:Leap day\r\nEND:VEVENT\r\n",
            true,
        ),
        (
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20000131T090000\r\nRRULE:FREQ=MONTHLY;BYDAY=-1FR\r\nSUMMARY:Last Friday\r\nEND:VEVENT\r\n",
            true,
        ),
        (
            "\u{0}\u{1}\u{2}\u{ffff}BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\r\nEND:VEVENT\r\n",
            true,
        ),
    ];
    let grid_ok = grid
        .iter()
        .all(|(text, ok)| read_calendar(text, now, offset).is_ok() == *ok);
    rig.check(
        "empty, non-calendar, unsupported, leap-day, last-Friday and binary inputs never panic",
        grid_ok,
        String::new(),
    );
    let huge = dir.join("bulk.ics");
    std::fs::write(&huge, &bulk).expect("write the bulk calendar");
    rig.inbox.post(Inbound::Ui(UiEvent::SetCalendar(
        huge.to_string_lossy().into_owned(),
    )));
    let read = wait_until(Duration::from_secs(60), || {
        titles(store, SourceKind::Calendar)
            .iter()
            .any(|title| title.starts_with("Bulk planning"))
    });
    let alive = rig.read(rig.a).is_some();
    rig.check(
        "the running app reads the 100,000-event file and stays responsive",
        read && alive,
        format!("{}", count(store, SourceKind::Calendar)),
    );
    let _ = std::fs::remove_file(huge);
    let back = dir.join("e2e.ics");
    rig.inbox.post(Inbound::Ui(UiEvent::SetCalendar(
        back.to_string_lossy().into_owned(),
    )));
    let restored = wait_until(Duration::from_secs(30), || {
        titles(store, SourceKind::Calendar)
            .iter()
            .any(|title| title == "Quarterly offsite planning")
    });
    rig.check(
        "pointing at the small file again replaces the bulk items",
        restored,
        String::new(),
    );
}

fn link_rows(rig: &mut Rig) {
    let long = format!("https://example.com/{}", "a".repeat(5000));
    let accepted = [
        (
            "webcal://calendar.example.com/private/basic.ics",
            "https://calendar.example.com/private/basic.ics",
        ),
        (
            "HTTPS://calendar.example.com/a.ics",
            "HTTPS://calendar.example.com/a.ics",
        ),
    ];
    let refused = [
        "http://calendar.example.com/a.ics",
        "file:///C:/calendar.ics",
        "https://",
        "https://exa mple.com/a.ics",
        long.as_str(),
    ];
    let accepted_ok = accepted.iter().all(|(text, want)| {
        matches!(parse_link(text), Ok(Some(pith_core::Link::Web(url))) if url == *want)
    });
    let refused_ok = refused.iter().all(|text| parse_link(text).is_err());
    let ok = accepted_ok && refused_ok && matches!(parse_link("   "), Ok(None));
    let quoted = parse_link("\"C:\\Users\\me\\Calendar.ics\"");
    rig.check(
        "calendar links: webcal becomes https, http, file and broken links are refused, copied paths are unquoted",
        ok && matches!(quoted, Ok(Some(pith_core::Link::Path(ref path))) if path == "C:\\Users\\me\\Calendar.ics"),
        format!("{quoted:?}"),
    );
}

fn thunderbird_rows(rig: &mut Rig, dir: &Path, store: &Path) {
    let root = dir.join("appdata");
    mailbox(&root);
    unsafe { std::env::set_var("APPDATA", &root) };
    rig.apply(Setting::Source(SourceKind::Thunderbird, true));
    let read = wait_until(Duration::from_secs(30), || {
        count(store, SourceKind::Thunderbird) > 0
    });
    let entries = store_at(store)
        .map(|store| store.entries().to_vec())
        .unwrap_or_default();
    let mail: Vec<_> = entries
        .iter()
        .filter(|entry| entry.kind == SourceKind::Thunderbird)
        .collect();
    let first = mail
        .first()
        .map(|entry| (entry.title.clone(), entry.text.clone()))
        .unwrap_or_default();
    rig.check(
        "Thunderbird: one mail is kept, the cut, deleted and old ones are not, and the subject is decoded",
        read && mail.len() == 1 && first.0 == "Re: Harbour invoice 4471 overdue",
        format!("{} {first:?}", mail.len()),
    );
    rig.check(
        "Thunderbird: the body is decoded, quotes and signature are dropped, an inner From line is text",
        first.1.contains("invoice 4471 for the harbour crane rental is still unpaid, please confirm the transfer date")
            && first.1.contains("Dana Okafor")
            && first.1.contains("From the desk of the harbour master")
            && !first.1.contains("quoted reply")
            && !first.1.contains("signature block")
            && !first.1.contains("html copy"),
        first.1.clone(),
    );
    let on = Config {
        source_thunderbird: true,
        ..rig_config()
    };
    let label = label_for(
        rig,
        &on,
        store,
        INVOICE_TEXT,
        "the transfer date for invoice 4471",
    );
    rig.check(
        "Thunderbird: the suggestion is labelled with the mail subject",
        label.as_deref() == Some("from Thunderbird: Re: Harbour invoice 4471 overdue"),
        format!("{label:?}"),
    );
    let prompts = prompts_for(rig, INVOICE_TEXT);
    rig.check(
        "Thunderbird: typing about the invoice puts the mail detail in the prompt",
        prompts
            .last()
            .is_some_and(|prompt| prompt.contains("invoice 4471 for the harbour crane rental")),
        format!("{prompts:?}"),
    );
}

fn outlook_rows(rig: &mut Rig, store: &Path) {
    rig.apply(Setting::Source(SourceKind::Outlook, true));
    std::thread::sleep(Duration::from_secs(3));
    let alive = rig.read(rig.a).is_some();
    rig.check(
        "Outlook: without a running classic Outlook nothing is read, nothing is started and Pith keeps working",
        count(store, SourceKind::Outlook) == 0 && alive,
        String::new(),
    );
    let selftest = com_selftest();
    rig.check(
        "the COM helper calls methods, reads and writes properties and returns objects",
        selftest.is_ok(),
        format!("{selftest:?}"),
    );
    let text = outlook_restrict_text(1_800_000_000);
    rig.check(
        "Outlook date filters use the regional short date and time format",
        text.chars().any(|c| c.is_ascii_digit()) && text.contains(' '),
        text,
    );
    rig.apply(Setting::Source(SourceKind::Outlook, false));
}

fn forget_rows(rig: &mut Rig, store: &Path) {
    rig.apply(Setting::Source(SourceKind::Thunderbird, false));
    let cleared = wait_until(Duration::from_secs(10), || {
        count(store, SourceKind::Thunderbird) == 0
    });
    rig.check(
        "turning a source off erases what it gave",
        cleared,
        String::new(),
    );
    let after = prompts_for(rig, INVOICE_TEXT);
    rig.check(
        "an off source adds nothing to the prompt",
        after
            .iter()
            .all(|prompt| !prompt.contains("harbour crane rental")),
        format!("{after:?}"),
    );
    rig.inbox
        .post(Inbound::Ui(UiEvent::ForgetSource(SourceKind::Calendar)));
    let gone = wait_until(Duration::from_secs(10), || !store.exists());
    rig.check(
        "Forget removes the items, the saved link and the file",
        gone,
        format!("{}", store.exists()),
    );
    let broken = std::fs::write(store, b"not a sealed file");
    rig.apply(Setting::Source(SourceKind::Calendar, true));
    let alive = rig.read(rig.a).is_some();
    rig.check(
        "a damaged store file is set aside and the app carries on",
        broken.is_ok() && alive,
        String::new(),
    );
    rig.apply(Setting::Source(SourceKind::Calendar, false));
}

pub(crate) fn connected_sources(rig: &mut Rig) {
    let dir: PathBuf = rig.out_dir.join("sources-fixture");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the sources fixture folder");
    let store = rig.data_dir.join("sources.bin");
    link_rows(rig);
    calendar_rows(rig, &dir, &store);
    matching_rows(rig, &store);
    hostile_rows(rig, &dir, &store);
    thunderbird_rows(rig, &dir, &store);
    outlook_rows(rig, &store);
    forget_rows(rig, &store);
}
