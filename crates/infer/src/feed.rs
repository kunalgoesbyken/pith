use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
const NOT_MODIFIED: u16 = 304;

#[derive(Debug, PartialEq, Eq)]
pub enum Feed {
    Fresh { text: String, etag: Option<String> },
    Unchanged,
}

const RETRY: &str = "Pith will try again in a few minutes.";
const RECOPY: &str = "Copy the secret address again from your calendar settings.";

enum Status {
    AddressGone,
    Busy,
    Other,
}

fn classify(code: u16) -> Status {
    match code {
        401 | 403 | 404 | 410 => Status::AddressGone,
        429 | 500..=599 => Status::Busy,
        _ => Status::Other,
    }
}

fn message(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => {
            let said = format!("The calendar link answered with status {code}.");
            match classify(*code) {
                Status::AddressGone => {
                    format!("{said} The address may have been reset or removed. {RECOPY}")
                }
                Status::Busy => format!("{said} The calendar service is busy. {RETRY}"),
                Status::Other => format!("{said} Check the address. {RECOPY}"),
            }
        }
        ureq::Error::BodyExceedsLimit(_) => "The calendar link is too large to read.".to_string(),
        ureq::Error::Timeout(_) => format!(
            "The calendar link did not answer in time. Check your internet connection. {RETRY}"
        ),
        ureq::Error::RequireHttpsOnly(_) | ureq::Error::TooManyRedirects => {
            format!("The calendar link led somewhere Pith cannot use. {RECOPY}")
        }
        _ => format!(
            "Pith could not reach the calendar link. Check your internet connection. {RETRY}"
        ),
    }
}

pub fn fetch_feed(url: &str, limit: usize, etag: Option<&str>) -> Result<Feed, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .tls_config(crate::trust::tls())
        .timeout_global(Some(TIMEOUT))
        .build()
        .into();
    let mut request = agent.get(url);
    if let Some(tag) = etag {
        request = request.header("If-None-Match", tag);
    }
    let mut response = request.call().map_err(|error| message(&error))?;
    if response.status().as_u16() == NOT_MODIFIED {
        return Ok(Feed::Unchanged);
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let text = response
        .body_mut()
        .with_config()
        .limit(limit as u64 + 1)
        .read_to_string()
        .map_err(|error| message(&error))?;
    if text.len() > limit {
        return Err(message(&ureq::Error::BodyExceedsLimit(limit as u64)));
    }
    Ok(Feed::Fresh { text, etag })
}
