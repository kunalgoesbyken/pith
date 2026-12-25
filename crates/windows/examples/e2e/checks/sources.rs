use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use pith_core::{
    AppCatalog, Config, Forgetting, Memory, MemoryItem, MemoryKind, MemoryStore, Note, PauseSpan,
    Profile, Recall, Recent, Setting, SourceEntry, SourceKind, SourceStore, Sources, TrayCommand,
    WaitingItem, WaitingStore, Zone, civil_from_days, days_from_civil, parse_link, read_calendar,
    waiting_items,
};
use pith_infer::Feed;
use pith_windows::{
    DpapiVault, Gateway, Inbound, Live, UiEvent, com_selftest, outlook_restrict_text, system_zone,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::w;

use super::storage::confirm;
use crate::harness::actions::requests;
use crate::harness::fixtures::rig_config;
use crate::harness::rig::Rig;

const DAY: i64 = 86_400;
const CALENDAR_ENTRY_CAP: usize = pith_core::MAX_ENTRIES;
const OFFSITE_TEXT: &str =
    "I will bring the vendor shortlist and the travel budget to the offsite planning meeting, and ";
const INVOICE_TEXT: &str =
    "Could you confirm the transfer date for invoice 4471 on the harbour crane rental, because ";

type FeedHandler = Arc<dyn Fn(&str, Option<&str>) -> Result<Feed, String> + Send + Sync>;
type OutlookHandler = Arc<dyn Fn() -> Result<Vec<SourceEntry>, String> + Send + Sync>;

struct Script {
    feed: Option<FeedHandler>,
    requests: Vec<(String, Option<String>)>,
    outlook: Option<OutlookHandler>,
    outlook_calls: usize,
    deadline: Option<Duration>,
    hung_after: Option<Duration>,
    shift: i64,
}

static SCRIPT: Mutex<Script> = Mutex::new(Script {
    feed: None,
    requests: Vec::new(),
    outlook: None,
    outlook_calls: 0,
    deadline: None,
    hung_after: None,
    shift: 0,
});

fn script() -> MutexGuard<'static, Script> {
    SCRIPT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct Scripted;

impl Gateway for Scripted {
    fn feed(&self, url: &str, etag: Option<&str>) -> Result<Feed, String> {
        let handler = {
            let mut script = script();
            script
                .requests
                .push((url.to_string(), etag.map(str::to_string)));
            script.feed.clone()
        };
        match handler {
            Some(handler) => handler(url, etag),
            None => Live.feed(url, etag),
        }
    }

    fn outlook(&self, now: i64, zone: Zone<'_>) -> Result<Vec<SourceEntry>, String> {
        let handler = {
            let mut script = script();
            script.outlook_calls += 1;
            script.outlook.clone()
        };
        match handler {
            Some(handler) => handler(),
            None => Live.outlook(now, zone),
        }
    }

    fn deadline(&self) -> Duration {
        script().deadline.unwrap_or_else(|| Live.deadline())
    }

    fn hung_after(&self) -> Duration {
        script().hung_after.unwrap_or_else(|| Live.hung_after())
    }

    fn now(&self) -> i64 {
        Live.now() + script().shift
    }
}

struct Gate {
    open: Mutex<bool>,
    wake: Condvar,
}

impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            open: Mutex::new(false),
            wake: Condvar::new(),
        })
    }

    fn wait(&self) {
        let mut open = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        while !*open {
            open = self.wake.wait(open).unwrap_or_else(PoisonError::into_inner);
        }
    }

    fn release(&self) {
        *self.open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.wake.notify_all();
    }
}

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
    ics.push_str(&zone_block(
        "Asia/Kolkata",
        &[("STANDARD", "19450101T000000", "+0530", "+0530", "")],
    ));
    ics.push_str(&format!(
        "BEGIN:VEVENT\r\nUID:offsite@e2e\r\nDTSTART:{tomorrow}T150000\r\nDTEND:{tomorrow}T170000\r\nSUMMARY:Quarterly offsite planning\r\nLOCATION:Harbour Room 4\r\nATTENDEE;CN=\"Priya Shah: Ops\":mailto:priya@example.com\r\nDESCRIPTION:Bring the vendor shortlist and the travel budget and the catering quotes\\nJoin https://meet.e\r\n xample.com/abc123def\\nDial-in code 123456789012345678\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Wake the dragon\r\nEND:VALARM\r\nEND:VEVENT\r\n"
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
    ics.push_str(&format!(
        "BEGIN:VEVENT\r\nUID:plainbudget@e2e\r\nDTSTART:{tomorrow}T130000\r\nSUMMARY:Plain budget talk\r\nDESCRIPTION:Budget <5k per team, keep every receipt for the audit\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:htmlnotes@e2e\r\nDTSTART:{tomorrow}T140000\r\nSUMMARY:Html notes talk\r\nDESCRIPTION:<p>Bring the Q&amp;A sheet</p><br>Show &amp;lt;tag&amp;gt; as typed\r\nEND:VEVENT\r\n"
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
        "\nFrom - Mon Dec 01 10:30:00 2026\nFrom: Marta Silva <marta@example.com>\nSubject: Berth allocation notice\nDate: {}\nContent-Type: multipart/alternative; boundary=\"alt\"\n\n--alt\nContent-Type: text/html; charset=utf-8\n\n<p>Your berth allocation for the spring season is confirmed, please collect the keys from the harbour office.</p>\n--alt--\n",
        stamp(1)
    ));
    mbox.push_str(&format!(
        "\nFrom - Mon Dec 01 13:00:00 2026\nFrom: Omar <omar@example.com>\nSubject: Berth import rerun\nDate: {}\nContent-Type: multipart/mixed; boundary=\"bound\"\n\n--bound\nContent-Type: multipart/alternative; boundary=\"bound2\"\n\n--bound2\nContent-Type: text/plain; charset=utf-8\n\nPlease rerun the harbour import with --boundary=3 and confirm the berth number.\n--bound2--\n--bound--\n",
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
        "Plain budget talk",
        "Html notes talk",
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
    let note = |title: &str| {
        entries
            .iter()
            .find(|entry| entry.title == title)
            .map(|entry| entry.text.clone())
            .unwrap_or_default()
    };
    let (plain, html) = (note("Plain budget talk"), note("Html notes talk"));
    rig.check(
        "a plain description keeps its '<' text, an HTML one is stripped and decoded once",
        plain.contains("Budget <5k per team, keep every receipt for the audit")
            && html.contains("Bring the Q&A sheet")
            && html.contains("Show &lt;tag&gt; as typed")
            && !html.contains("<p>"),
        format!("{plain:?} {html:?}"),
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
        last.contains("Quarterly offsite planning") && last.contains("Priya Shah"),
        format!("{prompts:?}"),
    );
    rig.check(
        "the prompt never carries the meeting link or the dial-in code",
        !last.contains("meet.example.com") && !last.contains("123456789012345678"),
        last.clone(),
    );
    let label = label_for(rig, &on, store, OFFSITE_TEXT, "the catering quotes");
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
            && label_for(rig, config, store, OFFSITE_TEXT, "the catering quotes").is_none()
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
                .all(|prompt| !prompt.contains("Quarterly offsite planning")),
        format!("{during:?}"),
    );
}

fn hostile_rows(rig: &mut Rig, dir: &Path, store: &Path) {
    let offset = Zone::UTC;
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
                .is_ok_and(|entries| !entries.is_empty() && entries.len() <= CALENDAR_ENTRY_CAP),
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
        "a file over the size cap is refused whole, and too many events in the window are capped",
        read_calendar(&oversize, now, offset).is_err()
            && read_calendar(&too_many, now, offset)
                .is_ok_and(|entries| !entries.is_empty() && entries.len() <= CALENDAR_ENTRY_CAP),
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
        .iter()
        .find(|entry| entry.title == "Re: Harbour invoice 4471 overdue")
        .map(|entry| (entry.title.clone(), entry.text.clone()))
        .unwrap_or_default();
    rig.check(
        "Thunderbird: three mails are kept, the cut, deleted and old ones are not, and the subject is decoded",
        read && mail.len() == 3 && first.0 == "Re: Harbour invoice 4471 overdue",
        format!("{} {first:?}", mail.len()),
    );
    let berth = mail
        .iter()
        .find(|entry| entry.title == "Berth allocation notice")
        .map(|entry| entry.text.clone())
        .unwrap_or_default();
    rig.check(
        "Thunderbird: an HTML part that comes right before the closing boundary is read",
        berth.contains("berth allocation for the spring season is confirmed"),
        berth.clone(),
    );
    let rerun = mail
        .iter()
        .find(|entry| entry.title == "Berth import rerun")
        .map(|entry| entry.text.clone())
        .unwrap_or_default();
    rig.check(
        "Thunderbird: a boundary that starts like another one (bound2 inside bound) and a flag like --boundary=3 inside the text do not cut the mail",
        rerun.contains("Please rerun the harbour import with --boundary=3 and confirm the berth number"),
        rerun.clone(),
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
    let label = label_for(rig, &on, store, INVOICE_TEXT, "still unpaid");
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
            .is_some_and(|prompt| prompt.contains("still unpaid")),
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

fn zone_block(name: &str, observances: &[(&str, &str, &str, &str, &str)]) -> String {
    let mut block = format!("BEGIN:VTIMEZONE\r\nTZID:{name}\r\n");
    for (kind, start, from, to, rule) in observances {
        block.push_str(&format!(
            "BEGIN:{kind}\r\nDTSTART:{start}\r\nTZOFFSETFROM:{from}\r\nTZOFFSETTO:{to}\r\n{rule}END:{kind}\r\n"
        ));
    }
    block.push_str("END:VTIMEZONE\r\n");
    block
}

fn american_zone(name: &str, (standard, daylight): (&str, &str)) -> String {
    zone_block(
        name,
        &[
            (
                "STANDARD",
                "19701101T020000",
                daylight,
                standard,
                "RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\r\n",
            ),
            (
                "DAYLIGHT",
                "19700308T020000",
                standard,
                daylight,
                "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\n",
            ),
        ],
    )
}

fn shown(entries: &[SourceEntry], title: &str) -> Vec<String> {
    entries
        .iter()
        .filter(|entry| entry.title == title)
        .map(|entry| entry.text.lines().nth(1).unwrap_or_default().to_string())
        .collect()
}

fn zone_rows(rig: &mut Rig) {
    let now = days_from_civil(2027, 3, 8) * DAY;
    let kolkata = |_: i64| 19_800;
    let from_kolkata = Zone::new(&kolkata);
    let mut ics = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    ics.push_str(&american_zone("America/New_York", ("-0500", "-0400")));
    ics.push_str("BEGIN:VEVENT\r\nUID:la@e2e\r\nDTSTART;TZID=America/Los_Angeles:20270309T090000\r\nRRULE:FREQ=DAILY;COUNT=10\r\nEXDATE;TZID=America/Los_Angeles:20270311T090000\r\nSUMMARY:LA daily nine\r\nEND:VEVENT\r\n");
    ics.push_str("BEGIN:VEVENT\r\nUID:ny@e2e\r\nDTSTART;TZID=America/New_York:20270310T100000\r\nSUMMARY:NY single ten\r\nEND:VEVENT\r\n");
    ics.push_str("BEGIN:VEVENT\r\nUID:until@e2e\r\nDTSTART;TZID=America/Los_Angeles:20270309T210000\r\nRRULE:FREQ=DAILY;UNTIL=20270311T050000Z\r\nSUMMARY:LA until evening\r\nEND:VEVENT\r\n");
    ics.push_str("BEGIN:VEVENT\r\nUID:ist@e2e\r\nDTSTART;TZID=Asia/Kolkata:20270311T110000\r\nSUMMARY:Kolkata eleven\r\nEND:VEVENT\r\n");
    ics.push_str("BEGIN:VEVENT\r\nUID:lost@e2e\r\nDTSTART;TZID=Nowhere/Land:20270311T120000\r\nSUMMARY:Nowhere noon\r\nEND:VEVENT\r\n");
    ics.push_str("BEGIN:VEVENT\r\nUID:float@e2e\r\nDTSTART:20270311T130000\r\nSUMMARY:Floating one\r\nEND:VEVENT\r\n");
    ics.push_str(&american_zone("America/Los_Angeles", ("-0800", "-0700")));
    ics.push_str(&zone_block(
        "Asia/Kolkata",
        &[("STANDARD", "19450101T000000", "+0530", "+0530", "")],
    ));
    ics.push_str("END:VCALENDAR\r\n");
    let entries = read_calendar(&ics, now, from_kolkata).unwrap_or_default();
    let daily = shown(&entries, "LA daily nine");
    rig.check(
        "TZID: a daily 09:00 Los Angeles event read on a Kolkata clock keeps 09:00 Los Angeles time across the US change",
        daily.len() == 9
            && daily.contains(&"Sat 13 Mar at 22:30".to_string())
            && daily.contains(&"Mon 15 Mar at 21:30".to_string())
            && !daily.iter().any(|line| line.starts_with("Thu 11 Mar")),
        format!("{daily:?}"),
    );
    let evening = shown(&entries, "LA until evening");
    rig.check(
        "TZID: a UTC UNTIL ends a Los Angeles series on the right evening",
        evening == ["Wed 10 Mar at 10:30", "Thu 11 Mar at 10:30"],
        format!("{evening:?}"),
    );
    rig.check(
        "TZID: zones from the feed's VTIMEZONE are used wherever they sit; unknown zones are skipped, not guessed; floating times stay as written",
        shown(&entries, "NY single ten") == ["Wed 10 Mar at 20:30"]
            && shown(&entries, "Kolkata eleven") == ["Thu 11 Mar at 11:00"]
            && shown(&entries, "Nowhere noon").is_empty()
            && shown(&entries, "Floating one") == ["Thu 11 Mar at 13:00"],
        format!(
            "{:?} {:?} {:?} {:?}",
            shown(&entries, "NY single ten"),
            shown(&entries, "Kolkata eleven"),
            shown(&entries, "Nowhere noon"),
            shown(&entries, "Floating one")
        ),
    );
    let change = days_from_civil(2027, 3, 14) * DAY + 10 * 3600;
    let pacific = move |utc: i64| if utc < change { -8 * 3600 } else { -7 * 3600 };
    let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:before@e2e\r\nDTSTART:20270312T170000Z\r\nSUMMARY:UTC before the change\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:after@e2e\r\nDTSTART:20270316T170000Z\r\nSUMMARY:UTC after the change\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:series@e2e\r\nDTSTART:20270311T170000Z\r\nRRULE:FREQ=DAILY;COUNT=10\r\nSUMMARY:UTC series\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:wall@e2e\r\nDTSTART:20270316T090000\r\nSUMMARY:Floating after the change\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
    let entries = read_calendar(ics, now, Zone::new(&pacific)).unwrap_or_default();
    let at = |day: i64, hour: i64| (days_from_civil(2027, 3, day) * DAY + hour * 3600) as u64;
    let find = |title: &str| entries.iter().find(|entry| entry.title == title);
    let series = shown(&entries, "UTC series");
    rig.check(
        "DST: UTC times use the offset of their own day, before and after a change inside the window",
        shown(&entries, "UTC before the change") == ["Fri 12 Mar at 09:00"]
            && shown(&entries, "UTC after the change") == ["Tue 16 Mar at 10:00"]
            && series.contains(&"Sat 13 Mar at 09:00".to_string())
            && series.contains(&"Mon 15 Mar at 10:00".to_string())
            && find("UTC before the change").is_some_and(|entry| entry.at == at(12, 17))
            && find("UTC after the change").is_some_and(|entry| entry.at == at(16, 17))
            && find("Floating after the change").is_some_and(|entry| entry.at == at(16, 16)),
        format!("{series:?}"),
    );
    gap_rows(rig);
    repeat_rows(rig);
    let live = system_zone();
    let original = Command::new("tzutil")
        .arg("/g")
        .output()
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .unwrap_or_default();
    let switched = Command::new("tzutil")
        .args(["/s", "Pacific Standard Time"])
        .status()
        .is_ok_and(|status| status.success());
    let (winter, summer) = (at(1, 12) as i64 - 10 * DAY, at(1, 12) as i64 + 120 * DAY);
    let (cold, warm) = (live.offset_at(winter), live.offset_at(summer));
    let utc_back = live.to_utc(live.to_local(summer));
    let restored = original.is_empty()
        || Command::new("tzutil")
            .args(["/s", &original])
            .status()
            .is_ok_and(|status| status.success());
    rig.check(
        "DST: the Windows zone gives -08:00 in winter and -07:00 in summer for Pacific time, and converts back",
        switched && restored && cold == -8 * 3600 && warm == -7 * 3600 && utc_back == summer,
        format!("{switched} {restored} {cold} {warm} {utc_back} {original}"),
    );
}

fn gap_rows(rig: &mut Rig) {
    let utc = |_: i64| 0;
    let now = days_from_civil(2026, 3, 8) * DAY;
    let mut ics = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    ics.push_str(&american_zone("America/New_York", ("-0500", "-0400")));
    for (uid, local) in [
        ("gap", "20260308T023000"),
        ("edge", "20260308T020000"),
        ("after", "20260308T030000"),
        ("before", "20260308T013000"),
    ] {
        ics.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{uid}@e2e\r\nDTSTART;TZID=America/New_York:{local}\r\nSUMMARY:NY {uid}\r\nEND:VEVENT\r\n"
        ));
    }
    ics.push_str("END:VCALENDAR\r\n");
    let entries = read_calendar(&ics, now, Zone::new(&utc)).unwrap_or_default();
    let when = |title: &str| {
        entries
            .iter()
            .find(|entry| entry.title == title)
            .map(|entry| entry.at)
    };
    let at = |hour: i64, minute: i64| {
        (days_from_civil(2026, 3, 8) * DAY + hour * 3600 + minute * 60) as u64
    };
    rig.check(
        "DST: a local time inside the spring-forward gap uses the offset from before the gap (02:30 New York is 07:30Z)",
        when("NY gap") == Some(at(7, 30)),
        format!("{:?}", when("NY gap")),
    );
    rig.check(
        "DST: the first local time of the gap and the first one after it both land on 07:00Z, the time before the gap on 06:30Z",
        when("NY edge") == Some(at(7, 0))
            && when("NY after") == Some(at(7, 0))
            && when("NY before") == Some(at(6, 30)),
        format!("{:?} {:?} {:?}", when("NY edge"), when("NY after"), when("NY before")),
    );
}

fn repeat_rows(rig: &mut Rig) {
    let utc = |_: i64| 0;
    let now = days_from_civil(2027, 1, 20) * DAY;
    let mut ics = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    ics.push_str(&zone_block(
        "Test/Hours",
        &[(
            "STANDARD",
            "19700101T000000",
            "+0100",
            "+0100",
            "RRULE:FREQ=YEARLY;BYMONTH=1;BYMONTHDAY=1;BYHOUR=0\r\n",
        )],
    ));
    for (uid, start, rule) in [
        (
            "lastweekday",
            "20261231T100000",
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
        ),
        (
            "secondtolast",
            "20261230T100000",
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2",
        ),
        (
            "firstmonday",
            "20260105T100000",
            "FREQ=MONTHLY;BYDAY=MO;BYSETPOS=1",
        ),
        ("hourly", "20270125T100000", "FREQ=HOURLY;COUNT=5"),
        ("byhour", "20270125T100000", "FREQ=DAILY;BYHOUR=9,17"),
        (
            "weekly",
            "20270125T100000",
            "FREQ=WEEKLY;BYDAY=MO;BYSETPOS=1",
        ),
        ("ordinal", "20270125T100000", "FREQ=WEEKLY;BYDAY=2MO"),
        ("plain", "20270125T100000", "FREQ=WEEKLY;BYDAY=TU"),
    ] {
        ics.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:{uid}@e2e\r\nDTSTART:{start}\r\nRRULE:{rule}\r\nSUMMARY:Rule {uid}\r\nEND:VEVENT\r\n"
        ));
    }
    ics.push_str("BEGIN:VEVENT\r\nUID:zoned@e2e\r\nDTSTART;TZID=Test/Hours:20270122T090000\r\nSUMMARY:Rule zoned\r\nEND:VEVENT\r\n");
    ics.push_str("END:VCALENDAR\r\n");
    let entries = read_calendar(&ics, now, Zone::new(&utc)).unwrap_or_default();
    let last = shown(&entries, "Rule lastweekday");
    rig.check(
        "RRULE: the last weekday of the month (BYDAY=MO..FR, BYSETPOS=-1) is the Friday 29 Jan, not the Sunday 31st and not the first date",
        last == ["Fri 29 Jan at 10:00"],
        format!("{last:?}"),
    );
    let second = shown(&entries, "Rule secondtolast");
    rig.check(
        "RRULE: BYSETPOS=-2 is the weekday before the last one, and BYSETPOS=1 with BYDAY=MO is the first Monday, not every Monday",
        second == ["Thu 28 Jan at 10:00"] && shown(&entries, "Rule firstmonday") == ["Mon 1 Feb at 10:00"],
        format!("{second:?} {:?}", shown(&entries, "Rule firstmonday")),
    );
    rig.check(
        "RRULE: a rule Pith cannot repeat correctly (hourly, BYHOUR, BYSETPOS in a weekly rule, a numbered weekday in a weekly rule) is skipped, not shown once",
        ["hourly", "byhour", "weekly", "ordinal"]
            .iter()
            .all(|uid| shown(&entries, &format!("Rule {uid}")).is_empty()),
        format!("{:?}", entries.iter().map(|entry| entry.title.clone()).collect::<Vec<_>>()),
    );
    rig.check(
        "RRULE: a plain weekly rule still repeats, and a time zone whose rule carries BYHOUR is still used",
        shown(&entries, "Rule plain") == ["Tue 26 Jan at 10:00", "Tue 2 Feb at 10:00"]
            && shown(&entries, "Rule zoned") == ["Fri 22 Jan at 08:00"],
        format!(
            "{:?} {:?}",
            shown(&entries, "Rule plain"),
            shown(&entries, "Rule zoned")
        ),
    );
}

fn feed_ics(events: &[(&str, i64)]) -> String {
    let mut ics = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    for (index, (title, day)) in events.iter().enumerate() {
        ics.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:feed{index}@e2e\r\nDTSTART:{}T100000\r\nSUMMARY:{title}\r\nEND:VEVENT\r\n",
            day_text(*day)
        ));
    }
    ics.push_str("END:VCALENDAR\r\n");
    ics
}

fn fresh(text: &str) -> Result<Feed, String> {
    Ok(Feed::Fresh {
        text: text.to_string(),
        etag: None,
    })
}

fn set_link(rig: &Rig, link: &str) {
    rig.inbox
        .post(Inbound::Ui(UiEvent::SetCalendar(link.to_string())));
}

fn has(store: &Path, title: &str) -> bool {
    titles(store, SourceKind::Calendar)
        .iter()
        .any(|found| found == title)
}

fn requested() -> Vec<(String, Option<String>)> {
    script().requests.clone()
}

fn feed_rows(rig: &mut Rig, store: &Path) {
    let link = "https://calendar.example.test/private.ics";
    let text = feed_ics(&[("Feed near event", 1), ("Feed later event", 15)]);
    script().requests.clear();
    script().feed = Some(Arc::new(move |_, etag| {
        if etag == Some("v1") {
            Ok(Feed::Unchanged)
        } else {
            Ok(Feed::Fresh {
                text: text.clone(),
                etag: Some("v1".to_string()),
            })
        }
    }));
    set_link(rig, link);
    let first = wait_until(Duration::from_secs(15), || has(store, "Feed near event"));
    rig.check(
        "a web calendar is read through the feed, and only events inside the 14-day window are kept",
        first && !has(store, "Feed later event"),
        format!("{:?}", titles(store, SourceKind::Calendar)),
    );
    rig.inbox.post(Inbound::Ui(UiEvent::RefreshSources));
    let second = wait_until(Duration::from_secs(15), || requested().len() >= 2);
    std::thread::sleep(Duration::from_millis(500));
    rig.check(
        "304 on the same day: the saved events stay and the ETag is sent back",
        second && requested()[1].1.as_deref() == Some("v1") && has(store, "Feed near event"),
        format!("{:?}", requested()),
    );
    script().shift = DAY;
    rig.inbox.post(Inbound::Ui(UiEvent::RefreshSources));
    let later = wait_until(Duration::from_secs(15), || has(store, "Feed later event"));
    rig.check(
        "304 then a new day: the ETag is dropped, the feed is read again and the window moves forward to find new events",
        later && requested().len() >= 3 && requested()[2].1.is_none(),
        format!("{:?}", requested()),
    );
    script().shift = 0;
}

fn link_change_rows(rig: &mut Rig, store: &Path) {
    let slow = Gate::new();
    let slower = Gate::new();
    let (first, second) = (
        feed_ics(&[("Slow link event", 1)]),
        feed_ics(&[("Second link event", 1)]),
    );
    let (late, other) = (
        feed_ics(&[("Late cleared event", 1)]),
        feed_ics(&[("Other link event", 1)]),
    );
    let (hold, hold_more) = (slow.clone(), slower.clone());
    script().requests.clear();
    script().feed = Some(Arc::new(move |url, _| match url {
        "https://calendar.example.test/slow.ics" => {
            hold.wait();
            fresh(&first)
        }
        "https://calendar.example.test/second.ics" => fresh(&second),
        "https://calendar.example.test/slower.ics" => {
            hold_more.wait();
            fresh(&late)
        }
        _ => fresh(&other),
    }));
    set_link(rig, "https://calendar.example.test/slow.ics");
    let cleared = wait_until(Duration::from_secs(10), || {
        count(store, SourceKind::Calendar) == 0
    });
    let started = wait_until(Duration::from_secs(10), || {
        requested()
            .iter()
            .any(|(url, _)| url.ends_with("/slow.ics"))
    });
    rig.check(
        "changing the calendar link drops the old link's events at once",
        cleared && started,
        format!("{:?}", titles(store, SourceKind::Calendar)),
    );
    set_link(rig, "https://calendar.example.test/second.ics");
    let read = wait_until(Duration::from_secs(15), || has(store, "Second link event"));
    slow.release();
    std::thread::sleep(Duration::from_millis(1500));
    let found = titles(store, SourceKind::Calendar);
    rig.check(
        "a read that started under the old link is dropped when it finishes late",
        read && found == ["Second link event"],
        format!("{found:?}"),
    );
    set_link(rig, "https://calendar.example.test/slower.ics");
    let waiting = wait_until(Duration::from_secs(10), || {
        requested()
            .iter()
            .any(|(url, _)| url.ends_with("/slower.ics"))
    });
    let before = requested().len();
    set_link(rig, "");
    let emptied = wait_until(Duration::from_secs(10), || {
        count(store, SourceKind::Calendar) == 0
    });
    slower.release();
    std::thread::sleep(Duration::from_millis(1500));
    rig.check(
        "clearing the calendar link clears its events, drops a read in flight and reads nothing new",
        waiting && emptied && count(store, SourceKind::Calendar) == 0 && requested().len() == before,
        format!("{:?}", titles(store, SourceKind::Calendar)),
    );
    script().feed = None;
}

fn outlook_entry(title: &str, text: &str) -> SourceEntry {
    SourceEntry {
        kind: SourceKind::Outlook,
        title: title.to_string(),
        text: format!(
            "{title}
{text}"
        ),
        at: Live.now().unsigned_abs(),
    }
}

fn hung_outlook_rows(rig: &mut Rig, store: &Path) {
    let gate = Gate::new();
    let hold = gate.clone();
    let reads = Arc::new(AtomicUsize::new(0));
    {
        let mut script = script();
        script.outlook_calls = 0;
        script.deadline = Some(Duration::from_secs(3));
        script.outlook = Some(Arc::new(move || {
            if reads.fetch_add(1, Ordering::SeqCst) == 0 {
                hold.wait();
                return Ok(vec![outlook_entry(
                    "Late Outlook meeting",
                    "booked after the read gave up",
                )]);
            }
            Ok(vec![outlook_entry(
                "Recovered Outlook meeting",
                "read after Outlook answered again",
            )])
        }));
    }
    rig.apply(Setting::Source(SourceKind::Outlook, true));
    std::thread::sleep(Duration::from_secs(6));
    rig.apply(Setting::Source(SourceKind::Outlook, false));
    rig.apply(Setting::Source(SourceKind::Outlook, true));
    std::thread::sleep(Duration::from_secs(1));
    let calls = script().outlook_calls;
    let alive = rig.read(rig.a).is_some();
    rig.check(
        "Outlook hung: after the deadline Pith keeps working and does not stack a second read on the stuck one",
        calls == 1 && alive && count(store, SourceKind::Outlook) == 0,
        format!("{calls} {alive}"),
    );
    gate.release();
    let recovered = wait_until(Duration::from_secs(15), || {
        titles(store, SourceKind::Outlook)
            .iter()
            .any(|title| title == "Recovered Outlook meeting")
    });
    let found = titles(store, SourceKind::Outlook);
    rig.check(
        "Outlook hung: a late answer from the abandoned read is ignored",
        recovered && !found.iter().any(|title| title == "Late Outlook meeting"),
        format!("{found:?}"),
    );
    rig.check(
        "Outlook hung: once the stuck read ends, Outlook is read again",
        recovered && script().outlook_calls == 2,
        format!("{}", script().outlook_calls),
    );
    {
        let mut script = script();
        script.outlook = None;
        script.deadline = None;
    }
    rig.apply(Setting::Source(SourceKind::Outlook, false));
}

fn hung_for_good_rows(rig: &mut Rig, store: &Path) {
    let gate = Gate::new();
    let hold = gate.clone();
    let reads = Arc::new(AtomicUsize::new(0));
    {
        let mut script = script();
        script.outlook_calls = 0;
        script.deadline = Some(Duration::from_secs(2));
        script.hung_after = Some(Duration::from_secs(5));
        script.outlook = Some(Arc::new(move || {
            if reads.fetch_add(1, Ordering::SeqCst) == 0 {
                hold.wait();
                return Ok(Vec::new());
            }
            Ok(vec![outlook_entry(
                "Meeting after a stuck read",
                "read again once Pith stopped waiting",
            )])
        }));
    }
    rig.apply(Setting::Source(SourceKind::Outlook, true));
    let recovered = wait_until(Duration::from_secs(40), || {
        titles(store, SourceKind::Outlook)
            .iter()
            .any(|title| title == "Meeting after a stuck read")
    });
    let calls = script().outlook_calls;
    rig.check(
        "Outlook hung for good: after a long wait Pith stops waiting for the stuck read and reads again",
        recovered && calls == 2,
        format!("{recovered} {calls}"),
    );
    gate.release();
    std::thread::sleep(Duration::from_secs(1));
    let after = titles(store, SourceKind::Outlook);
    rig.check(
        "Outlook hung for good: the answer that finally comes from the abandoned read changes nothing",
        after == ["Meeting after a stuck read"],
        format!("{after:?}"),
    );
    {
        let mut script = script();
        script.outlook = None;
        script.deadline = None;
        script.hung_after = None;
    }
    rig.apply(Setting::Source(SourceKind::Outlook, false));
}

fn empty_read_rows(rig: &mut Rig, store: &Path) {
    std::thread::sleep(Duration::from_millis(800));
    script().outlook = Some(Arc::new(|| Ok(Vec::new())));
    rig.apply(Setting::Source(SourceKind::Outlook, true));
    let read = wait_until(Duration::from_secs(30), || {
        store_at(store).is_some_and(|saved| saved.synced(SourceKind::Outlook).is_some())
    });
    rig.check(
        "a read that finds nothing is still remembered as read, so the list does not say it is waiting for the first read",
        read,
        format!("{}", store.exists()),
    );
    script().outlook = None;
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
        after.iter().all(|prompt| !prompt.contains("still unpaid")),
        format!("{after:?}"),
    );
    confirm(
        rig,
        UiEvent::ForgetSource(SourceKind::Calendar),
        w!("Forget connected source"),
    );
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
        "a store file damaged while Pith runs does not stop the app",
        broken.is_ok() && alive,
        String::new(),
    );
    rig.apply(Setting::Source(SourceKind::Calendar, false));
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

fn waiting_now(config: &Config, marks: &Path, memory: &[MemoryItem]) -> Vec<WaitingItem> {
    let at = now();
    let marks = WaitingStore::open(marks.to_path_buf(), Box::new(DpapiVault), at)
        .expect("open the waiting marks");
    waiting_items(config, memory, &marks, (at, system_zone()))
}

fn promised(text: &str, app: &str, title: &str) -> Note {
    Note {
        kind: MemoryKind::Wrote,
        text: text.to_string(),
        app: app.to_string(),
        title: title.to_string(),
        full_title: format!("{title} - Acme takeover"),
    }
}

fn waiting_rows(rig: &mut Rig, dir: &Path) {
    let marks = dir.join("promise-marks.bin");
    let at = now();
    let mut memory = MemoryStore::open(dir.join("promises.bin"), Box::new(DpapiVault), at)
        .expect("open the memory");
    let kept = "I'll send the revised budget to Dana tomorrow.";
    let split = "I'll send the deck tomorrow.";
    memory.add(
        vec![
            promised(kept, "slack", "Team"),
            promised(&format!("Thanks for waiting. {split}"), "slack", "Team"),
            promised(
                "I'll send the file over. The match is on Friday btw.",
                "slack",
                "Team",
            ),
            promised("I'll send the budget next Friday maybe.", "slack", "Team"),
            promised("She'll send the revised budget tomorrow.", "slack", "Team"),
            promised("I won't send the revised budget tomorrow.", "slack", "Team"),
            promised(
                "Do you think I'll send the budget tomorrow?",
                "slack",
                "Team",
            ),
            promised("Will you send the budget tomorrow?", "slack", "Team"),
            promised("I'll take Friday off.", "slack", "Team"),
            promised("Ich schicke dir das Budget morgen noch.", "slack", "Team"),
            Note {
                full_title: "Quotes - Birch".to_string(),
                ..promised("I'll call the vendor tomorrow, ok?", "chrome", "Quotes")
            },
            promised(
                "I'll call the supplier tomorrow.",
                "notepad",
                "Private plans",
            ),
        ],
        at,
    );
    let items =
        |config: &Config, memory: &MemoryStore| waiting_now(config, &marks, &memory.fresh(at));
    let on = Config {
        waiting: true,
        long_memory: true,
        ..rig_config()
    };
    let found = items(&on, &memory);
    let whats: Vec<_> = found.iter().map(|item| item.what.as_str()).collect();
    rig.check(
        "Waiting: only first-person promises with a day in the same sentence are listed, and the row shows that sentence",
        whats.len() == 4
            && [kept, split].iter().all(|text| whats.contains(text))
            && found.iter().all(|item| item.when == "tomorrow"),
        format!("{found:?}"),
    );
    let quiet = [
        Config {
            waiting: false,
            ..on.clone()
        },
        Config {
            long_memory: false,
            ..on.clone()
        },
    ];
    rig.check(
        "Waiting: nothing is listed while Waiting for you or Memory is off",
        quiet.iter().all(|config| items(config, &memory).is_empty()),
        String::new(),
    );
    let mut skipped = on.clone();
    skipped.skip_memory("notepad");
    let hidden = Config {
        private_titles: vec!["quotes".into()],
        ..on.clone()
    };
    rig.check(
        "Waiting: an app that is Not kept and a window kept out give no promises",
        items(&skipped, &memory).len() == 3 && items(&hidden, &memory).len() == 3,
        format!("{:?}", items(&skipped, &memory)),
    );
    let hidden_later = Config {
        private_titles: vec!["acme".into()],
        ..on.clone()
    };
    let left = items(&hidden_later, &memory);
    rig.check(
        "Waiting: a hidden word that is only in the later part of the window title keeps its promises out",
        left.len() == 1 && left[0].who == "chrome",
        format!("{left:?}"),
    );
    let key = found
        .iter()
        .find(|item| item.what == kept)
        .map(|item| item.key.clone())
        .unwrap_or_default();
    let mut marked =
        WaitingStore::open(marks.clone(), Box::new(DpapiVault), at).expect("open the marks");
    marked.mark(&key, at).expect("remember Not this");
    rig.check(
        "Waiting: Not this is remembered in the encrypted file and the sentence stays out",
        !items(&on, &memory).iter().any(|item| item.what == kept)
            && std::fs::read(&marks).is_ok_and(|bytes| !contains_bytes(&bytes, &key)),
        String::new(),
    );
    memory
        .forget_by(
            &Forgetting::Window {
                app: "slack".into(),
                title: "Team".into(),
            },
            &AppCatalog::EMPTY,
            at,
        )
        .expect("forget the window");
    rig.check(
        "Waiting: forgetting a window in Memory removes its promises",
        items(&on, &memory).len() == 2
            && items(&on, &memory).iter().all(|item| item.who != "slack"),
        format!("{:?}", items(&on, &memory)),
    );
    memory
        .forget_by(
            &Forgetting::Last(Duration::from_secs(3600)),
            &AppCatalog::EMPTY,
            at,
        )
        .expect("forget the last hour");
    rig.check(
        "Waiting: forgetting the last hour in Memory removes the rest",
        items(&on, &memory).is_empty(),
        String::new(),
    );
    let _ = std::fs::remove_file(&marks);
}

pub(crate) fn connected_sources(rig: &mut Rig) {
    let dir: PathBuf = rig.out_dir.join("sources-fixture");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the sources fixture folder");
    let store = rig.data_dir.join(SourceStore::FILE);
    link_rows(rig);
    calendar_rows(rig, &dir, &store);
    matching_rows(rig, &store);
    hostile_rows(rig, &dir, &store);
    thunderbird_rows(rig, &dir, &store);
    outlook_rows(rig, &store);
    zone_rows(rig);
    feed_rows(rig, &store);
    link_change_rows(rig, &store);
    hung_outlook_rows(rig, &store);
    hung_for_good_rows(rig, &store);
    forget_rows(rig, &store);
    empty_read_rows(rig, &store);
    waiting_rows(rig, &dir);
}
