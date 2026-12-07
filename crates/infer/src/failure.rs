use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub message: String,
    pub retry_automatically: bool,
    pub keeps_model: bool,
}

impl Failure {
    pub fn once(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry_automatically: false,
            keeps_model: false,
        }
    }

    pub fn damaged(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry_automatically: false,
            keeps_model: true,
        }
    }

    pub fn download(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            retry_automatically: true,
            keeps_model: true,
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            retry_automatically: true,
            keeps_model: false,
        }
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        message.to_string().into()
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}
