//! What the Python bridge reports, and the rules for reading it.
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    pub version: String,
    pub connected: bool,
    pub running: bool,
    pub recording: bool,
    pub engine: String,
    pub error: String,
    pub hotkey: String,
    pub toggle_hotkey: String,
    pub refiner: bool,
    pub refiner_installed: bool,
    pub refiner_offer: bool,
    pub typing_access: bool,
    pub hotkey_helper: String,
    pub recent: Vec<Dictation>,
    pub words: Vec<Word>,
    pub snippets: Vec<Snippet>,
    pub learned_words: Vec<String>,
    pub settings: Vec<Field>,
    pub job: Job,
    pub usage: Usage,
    pub restore_points: Vec<RestorePoint>,
    pub commands: Vec<VoiceCommand>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Dictation {
    pub text: String,
    /// Unix time; unknown for dictations kept by an older version.
    pub at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Word {
    pub word: String,
    #[serde(default)]
    pub phrases: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Snippet {
    pub phrase: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Bool,
    Choice,
    Shortcut,
    #[default]
    Text,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Field {
    pub section: String,
    pub group: String,
    pub key: String,
    pub label: String,
    pub hint: String,
    pub needs: String,
    pub kind: Kind,
    pub datatype: String,
    pub value: String,
    pub choices: Vec<Choice>,
}

impl Field {
    /// The label shown for *value*, or the value itself when it isn't listed.
    pub fn label_for<'a>(&'a self, value: &'a str) -> &'a str {
        self.choices
            .iter()
            .find(|c| c.value == value)
            .map_or(value, |c| c.label.as_str())
    }

    /// *text* as the JSON type the service expects, or None when it isn't one.
    pub fn parse(&self, text: &str) -> Option<Value> {
        let text = text.trim();
        match self.datatype.as_str() {
            "bool" => Some(Value::Bool(text == "true")),
            "int" => text.parse::<i64>().ok().map(Value::from),
            "float" => text
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .map(Value::from),
            _ => Some(Value::String(text.to_owned())),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Job {
    pub id: String,
    pub busy: bool,
    pub failed: bool,
    pub cancelled: bool,
    pub cancellable: bool,
    pub message: String,
    pub progress: u32,
    pub result: Value,
}

impl Job {
    /// What a finished job has to say: its result, or why it failed.
    pub fn outcome(&self) -> &str {
        match self.result.get("message").and_then(Value::as_str) {
            Some(message) if !self.failed && !self.cancelled => message,
            _ => &self.message,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub today: Period,
    pub week: Period,
    pub all: Period,
    pub streak: u32,
    pub wpm: u32,
    pub daily: Vec<Day>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Period {
    pub words: u64,
    pub dictations: u64,
    pub time: String,
    pub saved: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Day {
    pub day: String,
    pub date: String,
    pub words: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RestorePoint {
    pub label: String,
    pub path: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct VoiceCommand {
    pub group: String,
    pub section: String,
    pub phrase: String,
    pub detail: String,
    pub note: String,
}

/// Where dictation stands. Only a connected service is ever shown as working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Connecting,
    Missing,
    Off,
    Ready,
    Listening,
}

impl Snapshot {
    pub fn status(&self, loaded: bool) -> Status {
        match self {
            _ if !loaded => Status::Connecting,
            s if !s.connected => Status::Missing,
            s if s.recording => Status::Listening,
            s if s.running => Status::Ready,
            _ => Status::Off,
        }
    }

    pub fn field(&self, key: &str) -> Option<&Field> {
        self.settings.iter().find(|f| f.key == key)
    }

    /// A setting's saved value as people read it ("Parakeet Ultra v3").
    pub fn value_label(&self, key: &str) -> &str {
        self.field(key).map_or("", |f| f.label_for(&f.value))
    }
}

/// Case-insensitive search: every word of *query* somewhere in *texts*.
pub fn matches(query: &str, texts: &[&str]) -> bool {
    let haystack = texts.join("\n").to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| haystack.contains(word))
}

/// 8741 as "8,741".
pub fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        thousands(n as u64),
        if n == 1 { one } else { many }
    )
}

fn local(at: i64) -> libc::tm {
    let mut out = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&at, &mut out) };
    out
}

/// The clock time of a dictation, with the date when it isn't from today.
pub fn when(at: i64, now: i64) -> String {
    let (then, today) = (local(at), local(now));
    let time = format!("{:02}:{:02}", then.tm_hour, then.tm_min);
    if (then.tm_year, then.tm_yday) == (today.tm_year, today.tm_yday) {
        return time;
    }
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{} {}", then.tm_mday, MONTHS[then.tm_mon as usize % 12])
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
