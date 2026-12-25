use std::collections::BTreeMap;
use std::time::Instant;

use pith_core::{
    Completer, Config, CueKind, FieldParts, FieldSnapshot, Primer, REPLY_LEAD, RawCue, Recalled,
    Surrounding, build_reply, checked_reply,
};
use pith_infer::LlamaSession;

struct Message {
    language: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    text: &'static str,
}

const fn message(
    language: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    text: &'static str,
) -> Message {
    Message {
        language,
        label,
        values,
        text,
    }
}

const MESSAGES: [Message; 30] = [
    message(
        "en",
        "Message Body",
        &[("To", "Sarah Chen"), ("Subject", "Re: Q3 vendor contract")],
        "Hi, please find attached the revised vendor contract with the updated terms for the third quarter. Let me know if everything looks right on your side.",
    ),
    message("en", "Type a message", &[], "ok see you then!"),
    message(
        "en",
        "Message #design-team",
        &[],
        "Copy for the landing page is approved. Still waiting on the final hero visuals.",
    ),
    message(
        "en",
        "Message Body",
        &[("To", "Dana Whitfield")],
        "Could you send me the updated pricing before the end of the week? Thanks.",
    ),
    message(
        "en",
        "Message Body",
        &[("To", "Marco Rossi"), ("Subject", "Budget call")],
        "Are you free for a quick call on Thursday at 3 pm to go over the budget?",
    ),
    message(
        "en",
        "Message Body",
        &[("Subject", "Damaged order")],
        "My order arrived damaged and I would like a refund. The order number is 48213.",
    ),
    message(
        "en",
        "Type a message",
        &[],
        "We are having a small get together on Saturday evening. Can you make it?",
    ),
    message(
        "en",
        "Message Body",
        &[("To", "Daniel Park")],
        "Do you know who is handling the onboarding documents now? I cannot find them anywhere.",
    ),
    message(
        "de",
        "Nachrichtentext",
        &[("Betreff", "AW: Vertragsprüfung")],
        "Sehr geehrte Frau Becker, anbei sende ich Ihnen den überarbeiteten Vertragsentwurf mit den neuen Konditionen.",
    ),
    message(
        "de",
        "Nachricht schreiben",
        &[],
        "Hallo Tom, hast du morgen Zeit für ein kurzes Telefonat wegen des Angebots?",
    ),
    message(
        "de",
        "Nachrichtentext",
        &[("Betreff", "Bestellung")],
        "Guten Tag, leider ist meine Bestellung noch nicht angekommen. Können Sie den Status prüfen?",
    ),
    message(
        "de",
        "Nachricht schreiben",
        &[],
        "Hi, wollen wir am Freitag zusammen essen gehen?",
    ),
    message(
        "de",
        "Nachrichtentext",
        &[("Betreff", "Termin")],
        "Vielen Dank für Ihre Nachricht. Wir melden uns bis Mittwoch mit einem Termin.",
    ),
    message(
        "es",
        "Cuerpo del mensaje",
        &[("Para", "Marta Ruiz"), ("Asunto", "Reunión de seguimiento")],
        "Hola, ¿podemos confirmar con tiempo la reunión de esta semana? Gracias.",
    ),
    message(
        "es",
        "Cuerpo del mensaje",
        &[("Asunto", "Factura")],
        "Buenos días, adjunto la factura del mes pasado. Por favor confirma la recepción.",
    ),
    message(
        "es",
        "Escribe un mensaje",
        &[],
        "¿Vienes a cenar el sábado? Vamos a ser seis personas.",
    ),
    message(
        "es",
        "Cuerpo del mensaje",
        &[("Para", "Marta Ruiz")],
        "Hola Marta, el proveedor dice que el pedido llegará el lunes. ¿Te parece bien?",
    ),
    message(
        "es",
        "Escribe un mensaje",
        &[],
        "Gracias por tu ayuda con el informe, quedó muy bien.",
    ),
    message("hi", "संदेश लिखें", &[], "ठीक है भैया, मैं घर पर ही रहूँगा।"),
    message(
        "hi",
        "संदेश लिखें",
        &[("विषय", "मीटिंग")],
        "नमस्ते, क्या आप कल शाम को मीटिंग में आ सकते हैं?",
    ),
    message("hi", "संदेश लिखें", &[], "भाई, आज रात खाने पर आ रहे हो ना?"),
    message(
        "hi",
        "संदेश लिखें",
        &[("विषय", "ऑर्डर")],
        "आपका ऑर्डर कल तक पहुँच जाएगा। कृपया पता एक बार फिर से जाँच लें।",
    ),
    message(
        "ja",
        "本文",
        &[("宛先", "田中 太郎"), ("件名", "Re: ご依頼の件")],
        "お世話になっております。先週の打ち合わせの件、ありがとうございました。",
    ),
    message(
        "ja",
        "本文",
        &[("件名", "会議")],
        "明日の会議は十時からでよろしいでしょうか。",
    ),
    message(
        "ja",
        "本文",
        &[("宛先", "佐藤 花子")],
        "資料を送っていただけますか。今日中に確認したいです。",
    ),
    message(
        "ja",
        "メッセージを入力",
        &[],
        "週末は空いてる？ご飯でも行こうよ。",
    ),
    message(
        "zh",
        "输入消息",
        &[],
        "好的，我们这边已经收到资料了，稍后回复您。",
    ),
    message(
        "zh",
        "输入消息",
        &[("主题", "会议")],
        "明天下午三点开会，你能参加吗？",
    ),
    message(
        "zh",
        "输入消息",
        &[("主题", "快递")],
        "你好，我的快递还没到，能帮我查一下吗？",
    ),
    message("zh", "输入消息", &[], "周末有空吗？一起吃饭吧。"),
];

const NEUTRAL_LEAD: &str = "A short reply that only acknowledges the message and promises nothing:";

const EXAMPLES: [(&str, &str); 3] = [
    (
        "Can you send me the file today?",
        "Thanks for the message. I will get back to you soon.",
    ),
    (
        "¿Vienes a la reunión del jueves?",
        "Gracias por avisar. Te confirmo pronto.",
    ),
    (
        "Wollen wir uns nächste Woche treffen?",
        "Danke für die Nachricht. Ich melde mich bald bei Ihnen.",
    ),
];

fn shaped(prompt: &str, variant: usize) -> String {
    let lead = if variant == 1 || variant == 3 {
        NEUTRAL_LEAD
    } else {
        REPLY_LEAD
    };
    let shots = if variant >= 2 {
        EXAMPLES
            .iter()
            .map(|(message, reply)| format!("{message}\n{lead}\n{reply}\n\n"))
            .collect::<String>()
    } else {
        String::new()
    };
    let body = match prompt.rfind(REPLY_LEAD) {
        Some(at) => format!(
            "{}{lead}{}",
            &prompt[..at],
            &prompt[at + REPLY_LEAD.len()..]
        ),
        None => prompt.to_string(),
    };
    format!("{shots}{body}")
}

fn field(config: &Config, message: &Message) -> FieldSnapshot {
    let mut cues = vec![RawCue::new(CueKind::FieldLabel, None, message.label)];
    cues.extend(
        message
            .values
            .iter()
            .map(|(name, value)| RawCue::new(CueKind::FormValue, Some(name), value)),
    );
    cues.push(RawCue::new(CueKind::Message, None, message.text));
    FieldSnapshot::from_parts(
        config,
        FieldParts {
            field_id: 0,
            app: Some("bench".into()),
            window_title: String::new(),
            surrounding: Some(Surrounding {
                before: String::new(),
                after: String::new(),
            }),
            has_selection: false,
            is_password: false,
            composing: false,
            private_window: false,
            language: None,
            placement: None,
            style: Default::default(),
            after_color: None,
            nearby: cues,
        },
    )
}

pub fn run(
    session: &mut LlamaSession,
    config: &Config,
    (least_share, variant): (Option<f64>, usize),
    verbose: bool,
) {
    let mut shown = 0;
    let mut dropped: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by_language: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
    for message in &MESSAGES {
        let field = field(config, message);
        let mut request = build_reply(&field, config, &Primer::default(), &Recalled::default());
        request.prompt = shaped(&request.prompt, variant);
        let started = Instant::now();
        let completion = session.complete(&request, &|| false).expect("complete");
        let ms = started.elapsed().as_secs_f64() * 1e3;
        let verdict = checked_reply(&completion, &field, config, &request.prompt);
        let tally = by_language.entry(message.language).or_default();
        tally.1 += 1;
        match &verdict {
            Ok(_) => {
                shown += 1;
                tally.0 += 1;
            }
            Err(reason) => *dropped.entry(reason.name()).or_default() += 1,
        }
        if verbose {
            println!(
                "{:<3} {:>5.0} ms {:>3} tok {:>6.2} mean {:?} {:?}\n      raw {:?}",
                message.language,
                ms,
                completion.tokens,
                completion.mean_logprob.unwrap_or(f32::NAN),
                completion.stop,
                verdict,
                completion.text
            );
        }
    }
    let total = MESSAGES.len();
    let share = 100.0 * shown as f64 / total as f64;
    println!(
        "REPLIES {total} messages: shown {shown} ({share:.0}%), dropped {} {dropped:?}",
        total - shown
    );
    println!("REPLIES by language (shown, messages): {by_language:?}");
    if let Some(least) = least_share
        && share < least
    {
        eprintln!("replies shown {share:.0}% is below the floor {least}%");
        std::process::exit(1);
    }
}
