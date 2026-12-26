use serde::Serialize;
use serde_json::{Value, json};

pub type Result<T> = std::result::Result<T, Error>;

/// An error the interface can explain. `code` picks a sentence in the user's language,
/// `message` keeps the exact words of the server or of the system.
#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub detail: Value,
}

impl Error {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), detail: Value::Null }
    }

    pub fn with(mut self, detail: Value) -> Self {
        self.detail = detail;
        self
    }

    /// The link to the server is gone; a new connection may fix it.
    pub fn is_connection(&self) -> bool {
        matches!(self.code, "connection_lost" | "timeout" | "unreachable" | "refused" | "too_many")
    }

    pub fn cancelled() -> Self {
        Self::new("cancelled", "")
    }

    /// Turns an FTP refusal into something clear.
    pub fn from_reply(code: u16, text: &str) -> Self {
        let lower = text.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
        let kind = match code {
            421 | 530 if has(&["too many", "maximum", "limit"]) => "too_many",
            421 => "connection_lost",
            425 | 426 => "connection_lost",
            430 | 530 | 332 => "login",
            452 | 552 => "disk_full",
            500 | 502 | 504 => "unsupported",
            522 => "tls",
            _ if has(&["permission", "denied", "not allowed", "forbidden", "not permitted"]) => "denied",
            _ if has(&["not empty"]) => "not_empty",
            _ if has(&["exist"]) && !has(&["no such", "not exist", "doesn't"]) => "exists",
            _ if has(&["no such", "not found", "not exist", "doesn't", "cannot find"]) => "not_found",
            _ => "server",
        };
        Self::new(kind, text).with(json!({ "reply": code }))
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Error {}

/// The words of the system come in its own language, whatever the one of the app. Only the kind of
/// the error and its number are kept, and the interface has a sentence for each kind.
pub fn system_words(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        Some(number) => format!("{:?} (os error {number})", error.kind()),
        None => error.to_string(),
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        use std::io::ErrorKind::*;
        let code = match error.kind() {
            TimedOut => "timeout",
            ConnectionRefused => "refused",
            HostUnreachable | NetworkUnreachable | NetworkDown => "unreachable",
            ConnectionReset | ConnectionAborted | BrokenPipe | UnexpectedEof | NotConnected => "connection_lost",
            NotFound => "not_found",
            PermissionDenied => "denied",
            AlreadyExists => "exists",
            StorageFull => "disk_full",
            DirectoryNotEmpty => "not_empty",
            InvalidData => "tls",
            _ => "system",
        };
        Self::new(code, system_words(&error))
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::new("bad_request", error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_errors_have_no_language() {
        let refused = std::io::Error::from_raw_os_error(if cfg!(windows) { 10061 } else { 111 });
        if cfg!(any(windows, target_os = "linux")) {
            let error = Error::from(refused);
            assert_eq!(error.code, "refused");
            assert!(error.message.starts_with("ConnectionRefused (os error 1"), "{}", error.message);
        }
    }

    #[test]
    fn replies_become_clear_codes() {
        let code = |n, text| Error::from_reply(n, text).code;
        assert_eq!(code(530, "Login incorrect."), "login");
        assert_eq!(code(550, "Permission denied."), "denied");
        assert_eq!(code(550, "No such file or directory"), "not_found");
        assert_eq!(code(550, "/a: File exists"), "exists");
        assert_eq!(code(550, "Directory not empty"), "not_empty");
        assert_eq!(code(421, "Too many connections (8) from this IP"), "too_many");
        assert_eq!(code(552, "Disk full"), "disk_full");
        assert_eq!(code(550, "Failed to change directory."), "server");
    }
}
