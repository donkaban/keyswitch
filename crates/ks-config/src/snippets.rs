//! Text expander snippets: user-defined abbreviations that expand into single- or multi-line
//! text templates with date/time and clipboard placeholders.

use crate::config::set_aside_unreadable;
use crate::constants::{
    MAX_WORD_STROKES, SNIPPETS_FILE_NAME, SNIPPETS_STORE_SCHEMA_VERSION, SNIPPET_MAX_CHARACTERS, USER_DATA_JSON_INDENT,
};
use crate::history::data_dir;
use crate::logsetup::LocalTime;
use crate::pycompat::{create_parent, decode_text, write_text};
use ks_text::json::{dumps, loads};
use ks_text::pystr::casefold;
use ks_text::{Indent, JsonOptions};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

fn default_true() -> bool {
    true
}

/// One text expansion rule: typing `trigger` followed by a word boundary replaces it with the
/// rendered `replacement` template.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snippet {
    pub trigger: String,
    pub replacement: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl Snippet {
    #[must_use]
    pub fn new(trigger: &str, replacement: &str) -> Snippet {
        Snippet { trigger: trigger.to_owned(), replacement: replacement.to_owned(), enabled: true }
    }
}

/// Validation failure for a user-supplied snippet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidSnippet(pub String);

impl fmt::Display for InvalidSnippet {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for InvalidSnippet {}

/// Error returned when storing or updating snippets.
#[derive(Debug)]
pub enum SnippetError {
    Invalid(InvalidSnippet),
    Io(io::Error),
}

impl fmt::Display for SnippetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SnippetError::Invalid(error) => error.fmt(formatter),
            SnippetError::Io(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for SnippetError {}

impl From<InvalidSnippet> for SnippetError {
    fn from(error: InvalidSnippet) -> Self {
        SnippetError::Invalid(error)
    }
}

impl From<io::Error> for SnippetError {
    fn from(error: io::Error) -> Self {
        SnippetError::Io(error)
    }
}

/// Normalizes CRLF and CR line endings to LF.
#[must_use]
pub fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Validates and normalizes `(trigger, replacement)` before saving.
pub fn validate_snippet(trigger: &str, replacement: &str) -> Result<(String, String), InvalidSnippet> {
    let trigger = trigger.trim();
    if trigger.is_empty() {
        return Err(InvalidSnippet("Укажите сокращение".to_owned()));
    }
    if trigger.chars().any(char::is_whitespace) {
        return Err(InvalidSnippet("Сокращение не может содержать пробелы или переносы строк".to_owned()));
    }
    if trigger.chars().count() > MAX_WORD_STROKES {
        return Err(InvalidSnippet(format!("Сокращение длиннее {MAX_WORD_STROKES} символов")));
    }
    let replacement = normalize_newlines(replacement);
    if replacement.is_empty() {
        return Err(InvalidSnippet("Укажите текст подстановки".to_owned()));
    }
    if replacement.chars().count() > SNIPPET_MAX_CHARACTERS {
        return Err(InvalidSnippet(format!("Текст подстановки длиннее {SNIPPET_MAX_CHARACTERS} символов")));
    }
    Ok((trigger.to_owned(), replacement))
}

fn format_date_pattern(pattern: &str, now: &LocalTime) -> String {
    let mut output = String::with_capacity(pattern.len() + 8);
    let mut rest = pattern;
    let mut chars = rest.chars();
    while let Some(character) = chars.next() {
        if let Some(after) = rest.strip_prefix("YYYY") {
            output.push_str(&format!("{:04}", now.year));
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix("YY") {
            output.push_str(&format!("{:02}", now.year.rem_euclid(100)));
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix("MM") {
            output.push_str(&format!("{:02}", now.month));
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix("DD") {
            output.push_str(&format!("{:02}", now.day));
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix("HH") {
            output.push_str(&format!("{:02}", now.hour));
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix("mm") {
            output.push_str(&format!("{:02}", now.minute));
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix("ss") {
            output.push_str(&format!("{:02}", now.second));
            rest = after;
            chars = rest.chars();
        } else {
            output.push(character);
            rest = chars.as_str();
        }
    }
    output
}

#[derive(PartialEq, Eq)]
enum Placeholder<'a> {
    Date(Option<&'a str>),
    Time,
    DateTime,
    Clipboard,
}

fn parse_placeholder(inner: &str) -> Option<Placeholder<'_>> {
    let (raw_name, raw_arg) = match inner.split_once(':') {
        Some((name, arg)) => (name.trim(), Some(arg)),
        None => (inner.trim(), None),
    };
    let name = casefold(raw_name);
    if matches!(name.as_str(), "date" | "дата") {
        return Some(Placeholder::Date(raw_arg));
    }
    if raw_arg.is_some() {
        return None;
    }
    match name.as_str() {
        "time" | "время" => Some(Placeholder::Time),
        "datetime" | "датавремя" => Some(Placeholder::DateTime),
        "clipboard" | "буфер" => Some(Placeholder::Clipboard),
        _ => None,
    }
}

/// Returns `true` when `template` contains an unescaped `{clipboard}` / `{буфер}` placeholder.
#[must_use]
pub fn uses_clipboard(template: &str) -> bool {
    let mut rest = template;
    while let Some((_, after)) = rest.split_once('{') {
        if let Some(escaped) = after.strip_prefix('{') {
            rest = escaped;
            continue;
        }
        let Some((inner, tail)) = after.split_once('}') else {
            return false;
        };
        if parse_placeholder(inner) == Some(Placeholder::Clipboard) {
            return true;
        }
        rest = tail;
    }
    false
}

/// Renders `template`, substituting `{date}`, `{date:FORMAT}`, `{time}`, `{datetime}`, and `{clipboard}`
/// (plus Russian aliases `{дата}`, `{время}`, `{датавремя}`, `{буфер}`). Double braces `{{` / `}}`
/// produce literal braces, and unrecognized placeholders remain verbatim.
#[must_use]
pub fn render_snippet(template: &str, now: &LocalTime, clipboard: Option<&str>) -> String {
    let normalized = normalize_newlines(template);
    let mut output = String::with_capacity(normalized.len());
    let mut rest = normalized.as_str();
    let mut chars = rest.chars();
    while let Some(character) = chars.next() {
        if let Some(after) = rest.strip_prefix("{{") {
            output.push('{');
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix("}}") {
            output.push('}');
            rest = after;
            chars = rest.chars();
        } else if let Some(after) = rest.strip_prefix('{') {
            if let Some((inner, tail)) = after.split_once('}') {
                match parse_placeholder(inner) {
                    Some(Placeholder::Date(None)) => output.push_str(&format!("{:02}.{:02}.{:04}", now.day, now.month, now.year)),
                    Some(Placeholder::Date(Some(pattern))) => output.push_str(&format_date_pattern(pattern, now)),
                    Some(Placeholder::Time) => output.push_str(&format!("{:02}:{:02}", now.hour, now.minute)),
                    Some(Placeholder::DateTime) => {
                        output.push_str(&format!("{:02}.{:02}.{:04} {:02}:{:02}", now.day, now.month, now.year, now.hour, now.minute));
                    }
                    Some(Placeholder::Clipboard) => {
                        if let Some(text) = clipboard {
                            output.push_str(&normalize_newlines(text));
                        }
                    }
                    None => {
                        output.push('{');
                        output.push_str(inner);
                        output.push('}');
                    }
                }
                rest = tail;
                chars = rest.chars();
            } else {
                output.push('{');
                output.push_str(after);
                break;
            }
        } else {
            output.push(character);
            rest = chars.as_str();
        }
    }
    if output.chars().count() > SNIPPET_MAX_CHARACTERS {
        output.chars().take(SNIPPET_MAX_CHARACTERS).collect()
    } else {
        output
    }
}

/// Callback invoked after the snippet list changes.
pub type SnippetObserver = Arc<dyn Fn() + Send + Sync>;

#[derive(Serialize, Deserialize)]
struct SnippetFile {
    schema_version: i64,
    #[serde(default)]
    snippets: Vec<Snippet>,
}

/// Thread-safe store for text expander snippets backed by `snippets.json`.
pub struct SnippetStore {
    pub path: PathBuf,
    persist: bool,
    snippets: Mutex<Vec<Snippet>>,
    observers: Mutex<Vec<SnippetObserver>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl SnippetStore {
    /// Opens the snippet store at `path` (or `data_dir()/snippets.json`), tolerating missing or corrupt files.
    #[must_use]
    pub fn new(path: Option<PathBuf>) -> SnippetStore {
        let path = path.unwrap_or_else(|| data_dir().join(SNIPPETS_FILE_NAME));
        let loaded = load_snippets(&path);
        SnippetStore {
            path,
            persist: true,
            snippets: Mutex::new(loaded),
            observers: Mutex::new(Vec::new()),
        }
    }

    /// Creates an empty in-memory snippet store that does not read or write disk.
    #[must_use]
    pub fn in_memory() -> SnippetStore {
        SnippetStore {
            path: PathBuf::new(),
            persist: false,
            snippets: Mutex::new(Vec::new()),
            observers: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn list(&self) -> Vec<Snippet> {
        lock(&self.snippets).clone()
    }

    #[must_use]
    pub fn count(&self) -> usize {
        lock(&self.snippets).len()
    }

    /// Returns `true` if any enabled snippet trigger starts with `prefix` (case-insensitive).
    #[must_use]
    pub fn starts_with_prefix(&self, prefix: &str) -> bool {
        if prefix.is_empty() {
            return false;
        }
        let folded = casefold(prefix);
        lock(&self.snippets)
            .iter()
            .any(|snippet| snippet.enabled && casefold(&snippet.trigger).starts_with(&folded))
    }

    /// Finds an enabled snippet matching `token` (exact match first, then case-folded match).
    #[must_use]
    pub fn lookup(&self, token: &str) -> Option<Snippet> {
        if token.is_empty() {
            return None;
        }
        let snippets = lock(&self.snippets);
        if let Some(exact) = snippets.iter().find(|snippet| snippet.enabled && snippet.trigger == token) {
            return Some(exact.clone());
        }
        let folded = casefold(token);
        snippets.iter().find(|snippet| snippet.enabled && casefold(&snippet.trigger) == folded).cloned()
    }

    /// Adds a new snippet or updates the existing snippet with the same trigger (case-insensitive).
    pub fn upsert(&self, trigger: &str, replacement: &str, enabled: bool) -> Result<Snippet, SnippetError> {
        let (trigger, replacement) = validate_snippet(trigger, replacement)?;
        let snippet = Snippet { trigger, replacement, enabled };
        let key = casefold(&snippet.trigger);
        let snapshot = {
            let mut items = lock(&self.snippets);
            if let Some(existing) = items.iter_mut().find(|item| casefold(&item.trigger) == key) {
                existing.clone_from(&snippet);
            } else {
                items.push(snippet.clone());
            }
            items.clone()
        };
        self.save_snapshot(&snapshot)?;
        self.notify();
        Ok(snippet)
    }

    /// Removes the snippet matching `trigger` (case-insensitive). Returns `true` if one was removed.
    pub fn remove(&self, trigger: &str) -> Result<bool, SnippetError> {
        let key = casefold(trigger.trim());
        let (removed, snapshot) = {
            let mut items = lock(&self.snippets);
            let before = items.len();
            items.retain(|item| casefold(&item.trigger) != key);
            (items.len() != before, items.clone())
        };
        if removed {
            self.save_snapshot(&snapshot)?;
            self.notify();
        }
        Ok(removed)
    }

    /// Removes every snippet from the store.
    pub fn clear(&self) -> Result<(), SnippetError> {
        {
            let mut items = lock(&self.snippets);
            if items.is_empty() {
                return Ok(());
            }
            items.clear();
        }
        self.save_snapshot(&[])?;
        self.notify();
        Ok(())
    }

    pub fn subscribe(&self, observer: SnippetObserver) {
        lock(&self.observers).push(observer);
    }

    fn save_snapshot(&self, snippets: &[Snippet]) -> Result<(), SnippetError> {
        if !self.persist {
            return Ok(());
        }
        create_parent(&self.path)?;
        let payload = SnippetFile {
            schema_version: SNIPPETS_STORE_SCHEMA_VERSION,
            snippets: snippets.to_vec(),
        };
        let options = JsonOptions {
            ensure_ascii: false,
            indent: Some(Indent::Spaces(USER_DATA_JSON_INDENT)),
            ..JsonOptions::default()
        };
        let encoded = format!("{}\n", dumps(&payload, &options));
        write_text(&self.path, &encoded)?;
        Ok(())
    }

    fn notify(&self) {
        let observers = lock(&self.observers).clone();
        for observer in observers {
            observer();
        }
    }
}

fn load_snippets(path: &PathBuf) -> Vec<Snippet> {
    if !path.exists() {
        return Vec::new();
    }
    let Ok(raw) = std::fs::read(path) else {
        let _ = set_aside_unreadable(path);
        return Vec::new();
    };
    let Some(text) = decode_text(&raw, true) else {
        let _ = set_aside_unreadable(path);
        return Vec::new();
    };
    let Ok(parsed) = loads::<SnippetFile>(&text) else {
        let _ = set_aside_unreadable(path);
        return Vec::new();
    };
    let mut kept: Vec<Snippet> = Vec::new();
    for item in parsed.snippets {
        if let Ok((trigger, replacement)) = validate_snippet(&item.trigger, &item.replacement) {
            let key = casefold(&trigger);
            if !kept.iter().any(|existing| casefold(&existing.trigger) == key) {
                kept.push(Snippet { trigger, replacement, enabled: item.enabled });
            }
        }
    }
    kept
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn sample_time() -> LocalTime {
        LocalTime { year: 2026, month: 4, day: 7, hour: 9, minute: 5, second: 3, millisecond: 0 }
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ks-snippets-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("snippets.json")
    }

    #[test]
    fn validation_and_error_formatting() {
        assert!(validate_snippet("   ", "text").is_err());
        assert!(validate_snippet("two words", "text").is_err());
        assert!(validate_snippet(&"a".repeat(MAX_WORD_STROKES + 1), "text").is_err());
        assert!(validate_snippet(";ok", "").is_err());
        assert!(validate_snippet(";ok", &"x".repeat(SNIPPET_MAX_CHARACTERS + 1)).is_err());
        let (trigger, replacement) = validate_snippet(" ;sig ", "line1\r\nline2\rline3").unwrap();
        assert_eq!(trigger, ";sig");
        assert_eq!(replacement, "line1\nline2\nline3");

        let invalid = InvalidSnippet("bad".to_owned());
        assert_eq!(invalid.to_string(), "bad");
        assert_eq!(SnippetError::from(invalid).to_string(), "bad");
        let io_err = SnippetError::from(io::Error::other("disk"));
        assert_eq!(io_err.to_string(), "disk");
        assert_eq!(Snippet::new(";a", "b"), Snippet { trigger: ";a".to_owned(), replacement: "b".to_owned(), enabled: true });
    }

    #[test]
    fn template_rendering_supports_multiline_dates_clipboard_and_escapes() {
        let now = sample_time();
        assert_eq!(render_snippet("{date}", &now, None), "07.04.2026");
        assert_eq!(render_snippet("{дата}", &now, None), "07.04.2026");
        assert_eq!(render_snippet("{date:YYYY-MM-DD HH:mm:ss / YY}", &now, None), "2026-04-07 09:05:03 / 26");
        assert_eq!(render_snippet("{time} / {время}", &now, None), "09:05 / 09:05");
        assert_eq!(render_snippet("{datetime} / {датавремя}", &now, None), "07.04.2026 09:05 / 07.04.2026 09:05");
        assert_eq!(render_snippet("Hi,\n{clipboard}\n-- {дата}", &now, Some("line1\r\nline2")), "Hi,\nline1\nline2\n-- 07.04.2026");
        assert_eq!(render_snippet("[{буфер}]", &now, None), "[]");
        assert_eq!(
            render_snippet("{{date}} }} {unknown} {time:bad} {datetime:bad} {clipboard:bad} {unclosed", &now, None),
            "{date} } {unknown} {time:bad} {datetime:bad} {clipboard:bad} {unclosed"
        );
        assert!(uses_clipboard("prefix {clipboard} suffix"));
        assert!(uses_clipboard("prefix {БУФЕР}"));
        assert!(!uses_clipboard("escaped {{clipboard}} and {date}"));
        assert!(!uses_clipboard("unclosed {clipboard"));

        let oversized = render_snippet("{clipboard}", &now, Some(&"я".repeat(SNIPPET_MAX_CHARACTERS + 20)));
        assert_eq!(oversized.chars().count(), SNIPPET_MAX_CHARACTERS);
    }

    #[test]
    fn store_persists_matches_notifies_and_recovers_from_corrupt_files() {
        let in_mem = SnippetStore::in_memory();
        assert_eq!(in_mem.count(), 0);
        assert!(!in_mem.starts_with_prefix(""));
        assert!(!in_mem.starts_with_prefix(";"));
        assert_eq!(in_mem.lookup(""), None);
        in_mem.clear().unwrap();
        in_mem.upsert(";addr", "Москва,\nул. Примерная, 1", true).unwrap();
        assert!(in_mem.starts_with_prefix(";a"));
        assert_eq!(in_mem.lookup(";ADDR").unwrap().replacement, "Москва,\nул. Примерная, 1");
        assert!(!in_mem.remove(";missing").unwrap());
        assert!(in_mem.remove(";addr").unwrap());
        assert_eq!(in_mem.count(), 0);

        let path = temp_path("persist");
        let store = SnippetStore::new(Some(path.clone()));
        let notifications = Arc::new(AtomicUsize::new(0));
        let counter = notifications.clone();
        store.subscribe(Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        }));
        store.upsert(";sig", "С уважением,\nИван", true).unwrap();
        store.upsert(";SIG", "С уважением,\nКоманда", true).unwrap();
        store.upsert(";off", "disabled", false).unwrap();
        assert_eq!(store.count(), 2);
        assert_eq!(store.list().len(), 2);
        assert_eq!(store.lookup(";SIG").unwrap().replacement, "С уважением,\nКоманда");
        assert_eq!(store.lookup(";off"), None);
        assert!(!store.starts_with_prefix(";o"));
        assert_eq!(notifications.load(Ordering::SeqCst), 3);

        let reloaded = SnippetStore::new(Some(path.clone()));
        assert_eq!(reloaded.count(), 2);
        assert_eq!(reloaded.lookup(";sig").unwrap().replacement, "С уважением,\nКоманда");
        reloaded.clear().unwrap();
        assert_eq!(reloaded.count(), 0);

        // Corrupt JSON, invalid UTF-8, duplicate/invalid entries, and unreadable directory path.
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(SnippetStore::new(Some(path.clone())).count(), 0);

        std::fs::write(&path, [0xffu8, 0xfe]).unwrap();
        assert_eq!(SnippetStore::new(Some(path.clone())).count(), 0);

        std::fs::write(
            &path,
            r#"{"schema_version":1,"snippets":[{"trigger":";ok","replacement":"yes"},{"trigger":";OK","replacement":"dup"},{"trigger":"bad space","replacement":"no"}]}"#,
        )
        .unwrap();
        let filtered = SnippetStore::new(Some(path.clone()));
        assert_eq!(filtered.count(), 1);
        assert_eq!(filtered.lookup(";ok").unwrap().replacement, "yes");

        let dir_as_file = temp_path("dir-as-file");
        std::fs::create_dir_all(&dir_as_file).unwrap();
        assert_eq!(SnippetStore::new(Some(dir_as_file.clone())).count(), 0);
        let _ = std::fs::remove_dir_all(dir_as_file.parent().unwrap());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        let default_store = SnippetStore::new(None);
        assert!(default_store.path.ends_with(SNIPPETS_FILE_NAME));
    }
}
