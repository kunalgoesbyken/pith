use super::clock::Zone;
use super::mail::{Letter, letter_entry};
use super::{DAY, Entry, Kind, MAIL_DAYS, MONTHS};
use crate::civil::{HOUR, MINUTE, days_from_civil};
use crate::files::MIB;

pub const MAX_MBOX_BYTES: usize = 2 * MIB;
const MAX_MESSAGES: usize = 300;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_ENCODED_WORD: usize = 256;
const MAX_DEPTH: usize = 3;
const DELETED: u32 = 0x0008;

struct Headers(Vec<(String, String)>);

impl Headers {
    fn parse(block: &str) -> Self {
        let mut pairs: Vec<(String, String)> = Vec::new();
        for line in block.lines() {
            if line.starts_with([' ', '\t']) {
                if let Some((_, value)) = pairs.last_mut() {
                    value.push(' ');
                    value.push_str(line.trim());
                }
            } else if let Some((name, value)) = line.split_once(':') {
                pairs.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
            }
        }
        Self(pairs)
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    }
}

fn split_head(text: &str) -> (&str, &str) {
    if let Some(rest) = text
        .strip_prefix("\r\n")
        .or_else(|| text.strip_prefix('\n'))
    {
        return ("", rest);
    }
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_end_matches(['\r', '\n']).is_empty() {
            return (&text[..offset], &text[offset + line.len()..]);
        }
        if offset + line.len() > MAX_HEADER_BYTES {
            return (&text[..offset], "");
        }
        offset += line.len();
    }
    (text, "")
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).map(|digit| digit as u8)
}

fn quoted_printable(text: &str, underscore: bool) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'=' if bytes.get(at + 1) == Some(&b'\n') => at += 2,
            b'=' if bytes.get(at + 1) == Some(&b'\r') && bytes.get(at + 2) == Some(&b'\n') => {
                at += 3;
            }
            b'=' => match (
                bytes.get(at + 1).copied().and_then(hex),
                bytes.get(at + 2).copied().and_then(hex),
            ) {
                (Some(high), Some(low)) => {
                    out.push(high * 16 + low);
                    at += 3;
                }
                _ => {
                    out.push(b'=');
                    at += 1;
                }
            },
            b'_' if underscore => {
                out.push(b' ');
                at += 1;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    out
}

fn base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => continue,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    out
}

fn text_of_bytes(bytes: &[u8], charset: &str) -> String {
    let charset = charset.to_ascii_lowercase();
    let single_byte = [
        "iso-8859-1",
        "latin1",
        "windows-1252",
        "us-ascii",
        "iso-8859-15",
    ];
    if single_byte.contains(&charset.as_str()) {
        return bytes.iter().map(|byte| char::from(*byte)).collect();
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn encoded_word(remainder: &str) -> Option<(&str, &str)> {
    let window = remainder
        .as_bytes()
        .get(..MAX_ENCODED_WORD + 2)
        .unwrap_or(remainder.as_bytes());
    let end = window.windows(2).position(|pair| pair == b"?=")?;
    Some((&remainder[..end], &remainder[end + 2..]))
}

fn decode_words(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    let mut after_word = false;
    while let Some(at) = rest.find("=?") {
        let (before, tail) = rest.split_at(at);
        let mut parts = tail[2..].splitn(3, '?');
        let (charset, kind, remainder) = (parts.next(), parts.next(), parts.next());
        let decoded = match (charset, kind, remainder.and_then(encoded_word)) {
            (Some(charset), Some(kind), Some((data, after))) => {
                let bytes = match kind {
                    "b" | "B" => Some(base64(data)),
                    "q" | "Q" => Some(quoted_printable(data, true)),
                    _ => None,
                };
                bytes.map(|bytes| {
                    let charset = charset.split('*').next().unwrap_or(charset);
                    (text_of_bytes(&bytes, charset), after)
                })
            }
            _ => None,
        };
        match decoded {
            Some((word, after)) => {
                if !(after_word && before.trim().is_empty()) {
                    out.push_str(before);
                }
                out.push_str(&word);
                rest = after;
                after_word = true;
            }
            None => {
                out.push_str(before);
                out.push_str("=?");
                rest = &tail[2..];
                after_word = false;
            }
        }
    }
    out.push_str(rest);
    out
}

fn date_of(value: &str) -> Option<i64> {
    let value = value.split('(').next().unwrap_or(value).trim();
    let value = value.split_once(',').map_or(value, |(_, rest)| rest.trim());
    let mut words = value.split_whitespace();
    let day: i64 = words.next()?.parse().ok()?;
    let month_name = words.next()?;
    let short = month_name.get(..3)?;
    let month = MONTHS
        .iter()
        .position(|name| name.eq_ignore_ascii_case(short))? as i64
        + 1;
    let mut year: i64 = words.next()?.parse().ok()?;
    if year < 100 {
        year += if year >= 70 { 1900 } else { 2000 };
    }
    let mut clock = words.next()?.split(':');
    let hour: i64 = clock.next()?.parse().ok()?;
    let minute: i64 = clock.next()?.parse().ok()?;
    let second: i64 = clock.next().and_then(|part| part.parse().ok()).unwrap_or(0);
    let zone = words.next().unwrap_or("+0000");
    let shift = match zone.as_bytes() {
        [sign @ (b'+' | b'-'), rest @ ..] if rest.len() == 4 && zone.is_ascii() => {
            let hours: i64 = zone[1..3].parse().ok()?;
            let minutes: i64 = zone[3..5].parse().ok()?;
            let seconds = hours * HOUR + minutes * MINUTE;
            if *sign == b'-' { -seconds } else { seconds }
        }
        _ => 0,
    };
    if !(1970..=9999).contains(&year)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    Some(
        days_from_civil(year, month, day) * DAY + hour * HOUR + minute * MINUTE + second.min(59)
            - shift,
    )
}

fn content_type(value: Option<&str>) -> (String, Option<String>, String) {
    let value = value.unwrap_or("text/plain");
    let mut parts = value.split(';');
    let mime = parts
        .next()
        .unwrap_or("text/plain")
        .trim()
        .to_ascii_lowercase();
    let (mut boundary, mut charset) = (None, String::from("utf-8"));
    for part in parts {
        if let Some((key, value)) = part.split_once('=') {
            let value = value.trim().trim_matches('"').to_string();
            match key.trim().to_ascii_lowercase().as_str() {
                "boundary" => boundary = Some(value),
                "charset" => charset = value,
                _ => {}
            }
        }
    }
    (mime, boundary, charset)
}

fn decoded_body(headers: &Headers, body: &str, charset: &str) -> String {
    let encoding = headers
        .get("content-transfer-encoding")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let bytes = match encoding.as_str() {
        "quoted-printable" => quoted_printable(body, false),
        "base64" => base64(body),
        _ => return body.to_string(),
    };
    text_of_bytes(&bytes, charset)
}

fn parts<'a>(body: &'a str, marker: &str) -> Vec<&'a str> {
    let closing = format!("{marker}--");
    let mut found = Vec::new();
    let (mut open, mut offset) = (None, 0);
    for line in body.split_inclusive('\n') {
        let name = line.trim_end();
        if name == marker || name == closing {
            if let Some(start) = open.take() {
                found.push(&body[start..offset]);
            }
            if name == closing {
                return found;
            }
            open = Some(offset + line.len());
        }
        offset += line.len();
    }
    if let Some(start) = open {
        found.push(&body[start..]);
    }
    found
}

fn text_of(headers: &Headers, body: &str, depth: usize) -> Option<(String, bool)> {
    let (mime, boundary, charset) = content_type(headers.get("content-type"));
    if mime.starts_with("multipart/") {
        if depth >= MAX_DEPTH {
            return None;
        }
        let marker = format!("--{}", boundary?);
        let mut html = None;
        for content in parts(body, &marker) {
            let (head, inner) = split_head(content);
            match text_of(&Headers::parse(head), inner, depth + 1) {
                Some((text, false)) if !text.trim().is_empty() => return Some((text, false)),
                Some((text, true)) if html.is_none() => html = Some((text, true)),
                _ => {}
            }
        }
        return html;
    }
    match mime.as_str() {
        "text/plain" => Some((decoded_body(headers, body, &charset), false)),
        "text/html" => Some((decoded_body(headers, body, &charset), true)),
        _ => None,
    }
}

fn sender_of(value: &str) -> String {
    let decoded = decode_words(value);
    match decoded.split_once('<') {
        Some((name, _)) => name.trim().trim_matches('"').trim().to_string(),
        None if decoded.contains('@') => String::new(),
        None => decoded.trim().to_string(),
    }
}

fn skipped(headers: &Headers) -> bool {
    let status = headers
        .get("x-mozilla-status")
        .and_then(|value| u32::from_str_radix(value.trim(), 16).ok())
        .unwrap_or(0);
    let flagged = |name: &str, word: &str| {
        headers
            .get(name)
            .is_some_and(|value| value.trim().to_ascii_lowercase().starts_with(word))
    };
    status & DELETED != 0
        || flagged("x-spam-flag", "yes")
        || flagged("x-spam-status", "yes")
        || flagged("sensitivity", "private")
        || flagged("sensitivity", "confidential")
}

fn letter(segment: &str) -> Option<Letter> {
    let (_, rest) = segment.split_once('\n')?;
    let (head, body) = split_head(rest);
    let headers = Headers::parse(head);
    if skipped(&headers) {
        return None;
    }
    let at = date_of(headers.get("date")?)?;
    let (text, html) = text_of(&headers, body, 0).unwrap_or_default();
    Some(Letter {
        subject: decode_words(headers.get("subject").unwrap_or_default()),
        sender: sender_of(headers.get("from").unwrap_or_default()),
        at,
        body: text,
        html,
    })
}

fn boundaries(text: &str, partial: bool) -> Vec<usize> {
    let (mut starts, mut after_blank, mut offset) = (Vec::new(), !partial, 0);
    for line in text.split_inclusive('\n') {
        if line.starts_with("From ") && after_blank {
            starts.push(offset);
        }
        after_blank = line.trim_end_matches(['\r', '\n']).is_empty();
        offset += line.len();
    }
    starts
}

pub fn read_mbox(
    kind: Kind,
    bytes: &[u8],
    partial: bool,
    now: i64,
    (zone, limit): (Zone<'_>, usize),
) -> Vec<Entry> {
    let text = String::from_utf8_lossy(bytes);
    let starts = boundaries(&text, partial);
    let oldest = now - MAIL_DAYS * DAY;
    let mut letters: Vec<Letter> = Vec::new();
    for (index, start) in starts.iter().enumerate().rev().take(MAX_MESSAGES) {
        let end = starts.get(index + 1).copied().unwrap_or(text.len());
        letters.extend(
            letter(&text[*start..end]).filter(|found| (oldest..=now + DAY).contains(&found.at)),
        );
    }
    letters.sort_by_key(|found| std::cmp::Reverse(found.at));
    letters.truncate(limit);
    letters
        .iter()
        .map(|found| letter_entry(kind, found, zone))
        .collect()
}
