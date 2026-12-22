use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(30);
const NOT_MODIFIED: u16 = 304;

#[derive(Debug, PartialEq, Eq)]
pub enum Feed {
    Fresh { text: String, etag: Option<String> },
    Unchanged,
}

fn message(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => {
            format!("The calendar link answered with status {code}.")
        }
        ureq::Error::BodyExceedsLimit(_) => "The calendar link is too large to read.".to_string(),
        ureq::Error::Timeout(_) => "The calendar link did not answer in time.".to_string(),
        _ => "Pith could not reach the calendar link.".to_string(),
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
