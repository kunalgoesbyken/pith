use pith_core::{
    Appointment, Letter, Offset, SourceEntry, SourceKind, appointment_entry, civil_from_days,
    letter_entry,
};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::{
    DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS,
};
use windows::Win32::System::Com::{CLSIDFromProgID, IDispatch};
use windows::Win32::System::Ole::GetActiveObject;
use windows::core::{IUnknown, Interface, PCWSTR, w};

use super::dispatch::{Apartment, Obj, Val};

const CALENDAR_FOLDER: i32 = 9;
const INBOX_FOLDER: i32 = 6;
const SENT_FOLDER: i32 = 5;
const MAIL_CLASS: i32 = 43;
const PRIVATE: i32 = 2;
const MAX_APPOINTMENTS: usize = 300;
const MAX_MAIL: usize = 40;
const OLE_EPOCH_DAYS: f64 = 25_569.0;
const DAY: i64 = 86_400;
const NOT_RUNNING: &str = "Outlook is not running. Pith never starts it.";
const NOT_CLASSIC: &str = "Pith can only read classic Outlook.";

fn systemtime(local_secs: i64) -> SYSTEMTIME {
    let days = local_secs.div_euclid(DAY);
    let secs = local_secs.rem_euclid(DAY);
    let (year, month, day) = civil_from_days(days);
    SYSTEMTIME {
        wYear: year as u16,
        wMonth: month as u16,
        wDay: day as u16,
        wDayOfWeek: 0,
        wHour: (secs / 3600) as u16,
        wMinute: (secs % 3600 / 60) as u16,
        wSecond: (secs % 60) as u16,
        wMilliseconds: 0,
    }
}

fn text_of(buffer: &[u16], length: i32) -> String {
    let used = usize::try_from(length)
        .unwrap_or_default()
        .saturating_sub(1);
    String::from_utf16_lossy(&buffer[..used.min(buffer.len())])
}

#[doc(hidden)]
pub fn outlook_restrict_text(local_secs: i64) -> String {
    let time = systemtime(local_secs);
    let mut date = [0u16; 80];
    let mut clock = [0u16; 80];
    let date_length = unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            DATE_SHORTDATE,
            Some(&time),
            PCWSTR::null(),
            Some(&mut date),
            PCWSTR::null(),
        )
    };
    let clock_length = unsafe {
        GetTimeFormatEx(
            PCWSTR::null(),
            TIME_NOSECONDS,
            Some(&time),
            PCWSTR::null(),
            Some(&mut clock),
        )
    };
    format!(
        "{} {}",
        text_of(&date, date_length),
        text_of(&clock, clock_length)
    )
}

fn local_of(date: f64) -> i64 {
    ((date - OLE_EPOCH_DAYS) * DAY as f64).round() as i64
}

fn running() -> Result<Obj, String> {
    let class = unsafe { CLSIDFromProgID(w!("Outlook.Application")) }
        .map_err(|_| NOT_CLASSIC.to_string())?;
    let mut unknown: Option<IUnknown> = None;
    unsafe { GetActiveObject(&class, None, &mut unknown) }.map_err(|_| NOT_RUNNING.to_string())?;
    let dispatch: IDispatch = unknown
        .ok_or_else(|| NOT_RUNNING.to_string())?
        .cast()
        .map_err(|_| NOT_CLASSIC.to_string())?;
    Ok(Obj(dispatch))
}

fn items_in(
    session: &Obj,
    folder: i32,
    filter: &str,
    order: Option<(&str, bool)>,
) -> Result<Obj, String> {
    let items = session
        .call("GetDefaultFolder", &[Val::Int(folder)])?
        .obj()?
        .get("Items")?
        .obj()?;
    let restricted = items
        .call("Restrict", &[Val::Text(filter.to_string())])?
        .obj()?;
    if let Some((field, descending)) = order {
        restricted.call(
            "Sort",
            &[Val::Text(field.to_string()), Val::Flag(descending)],
        )?;
    }
    Ok(restricted)
}

fn each(
    items: &Obj,
    limit: usize,
    mut visit: impl FnMut(&Obj) -> Result<(), String>,
) -> Result<(), String> {
    let mut next = items.call("GetFirst", &[])?;
    for _ in 0..limit {
        let Val::Obj(item) = next else {
            break;
        };
        visit(&item)?;
        next = items.call("GetNext", &[])?;
    }
    Ok(())
}

fn appointments(session: &Obj, now: i64, offset: Offset) -> Result<Vec<SourceEntry>, String> {
    let local = now + offset.0;
    let from = (local.div_euclid(DAY) - pith_core::CALENDAR_BACK_DAYS) * DAY;
    let to = local + pith_core::CALENDAR_AHEAD_DAYS * DAY;
    let filter = format!(
        "[Start] < '{}' AND [End] > '{}'",
        outlook_restrict_text(to),
        outlook_restrict_text(from)
    );
    let items = session
        .call("GetDefaultFolder", &[Val::Int(CALENDAR_FOLDER)])?
        .obj()?
        .get("Items")?
        .obj()?;
    items.call("Sort", &[Val::Text("[Start]".into())])?;
    items.put("IncludeRecurrences", Val::Flag(true))?;
    let restricted = items.call("Restrict", &[Val::Text(filter)])?.obj()?;
    let mut found = Vec::new();
    each(&restricted, MAX_APPOINTMENTS, |item| {
        let sensitivity = item.get("Sensitivity")?.int().unwrap_or_default();
        let Some(start) = item.get("Start")?.date() else {
            return Ok(());
        };
        if sensitivity >= PRIVATE {
            return Ok(());
        }
        found.push(appointment_entry(
            SourceKind::Outlook,
            &Appointment {
                title: item.get("Subject")?.text(),
                start: local_of(start),
                all_day: item.get("AllDayEvent")?.flag(),
                place: item.get("Location")?.text(),
                people: Vec::new(),
                notes: String::new(),
            },
            offset,
        ));
        Ok(())
    })?;
    Ok(found)
}

fn mail(
    session: &Obj,
    (folder, field): (i32, &str),
    (now, offset): (i64, Offset),
    sent: bool,
) -> Result<Vec<SourceEntry>, String> {
    let since = now + offset.0 - pith_core::MAIL_DAYS * DAY;
    let filter = format!("[{field}] >= '{}'", outlook_restrict_text(since));
    let items = items_in(
        session,
        folder,
        &filter,
        Some((&format!("[{field}]"), true)),
    )?;
    let mut found = Vec::new();
    each(&items, MAX_MAIL, |item| {
        let class = item.get("Class")?.int();
        let sensitivity = item.get("Sensitivity")?.int().unwrap_or_default();
        let Some(date) = item.get(field)?.date() else {
            return Ok(());
        };
        if class != Some(MAIL_CLASS) || sensitivity >= PRIVATE {
            return Ok(());
        }
        let sender = if sent {
            "you".to_string()
        } else {
            item.get("SenderName")?.text()
        };
        found.push(letter_entry(
            SourceKind::Outlook,
            &Letter {
                subject: item.get("Subject")?.text(),
                sender,
                at: local_of(date) - offset.0,
                body: String::new(),
                html: false,
            },
            offset,
        ));
        Ok(())
    })?;
    Ok(found)
}

pub fn read(now: i64, offset: Offset) -> Result<Vec<SourceEntry>, String> {
    let _apartment = Apartment::enter()?;
    let session = running()?.get("Session")?.obj()?;
    let mut found = appointments(&session, now, offset)?;
    found.extend(mail(
        &session,
        (INBOX_FOLDER, "ReceivedTime"),
        (now, offset),
        false,
    )?);
    found.extend(mail(
        &session,
        (SENT_FOLDER, "SentOn"),
        (now, offset),
        true,
    )?);
    Ok(found)
}
