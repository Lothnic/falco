//! What the window shows and what the user has typed but not saved.
//!
//! This outlives the window: closing it with unsaved edits keeps them here.
use crate::bridge::{Bridge, Update};
use crate::instance::Route;
use crate::model::{Field, Job, Snapshot, Status};
use gpui::Context;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Page {
    #[default]
    Dictations,
    Words,
    Commands,
    Settings,
}

impl Page {
    pub const ALL: [Page; 4] = [
        Page::Dictations,
        Page::Words,
        Page::Commands,
        Page::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Dictations => "Dictations",
            Page::Words => "Words",
            Page::Commands => "Commands",
            Page::Settings => "Settings",
        }
    }

    pub fn search_hint(self) -> &'static str {
        match self {
            Page::Dictations => "Search dictations",
            Page::Words => "Search words",
            Page::Commands => "Search commands",
            Page::Settings => "Search settings",
        }
    }
}

/// Settings sections in the order of the index. The last three are pages of
/// their own rather than lists of fields.
pub const SECTIONS: [(&str, &str); 10] = [
    ("general", "General"),
    ("speech", "Speech"),
    ("audio", "Audio"),
    ("refiner", "Refiner"),
    ("text", "Text"),
    ("appearance", "Overlay"),
    ("advanced", "Advanced"),
    ("stats", "Usage"),
    ("updates", "Updates and backup"),
    ("help", "Help"),
];

pub fn section_title(id: &str) -> &'static str {
    SECTIONS.iter().find(|s| s.0 == id).map_or("", |s| s.1)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub error: bool,
}

/// A word or snippet being written. *old* is the entry it replaces, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Editor {
    pub old: Option<String>,
    pub first: String,
    pub second: String,
    pub saving: bool,
}

/// An action that needs a second look before it runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirm {
    pub title: String,
    pub detail: String,
    pub verb: &'static str,
    pub danger: bool,
    pub request: Value,
}

#[derive(Default)]
pub struct Store {
    pub loaded: bool,
    pub snapshot: Snapshot,
    pub page: Page,
    pub section: String,
    pub queries: BTreeMap<Page, String>,
    pub command_group: String,
    /// Unsaved settings, by key. A value put back to what is saved is removed.
    pub edits: BTreeMap<String, String>,
    pub saving: Option<Saving>,
    pub word: Option<Editor>,
    pub snippet: Option<Editor>,
    /// The dictation being edited: its original text and the changed copy.
    pub dictation: Option<(String, String)>,
    pub show_all: bool,
    pub notice: Option<Notice>,
    /// Counts notices, so an old one's timer can't remove a newer one.
    notice_count: usize,
    pub offer_closed: bool,
    /// The job this window has seen running, whose outcome is worth telling.
    watched_job: String,
    bridge: Option<Bridge>,
    /// What was sent, for tests, which have no bridge.
    pub sent: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saving {
    pub job: String,
    /// What was sent: an edit made since is not saved by this job.
    pub edits: BTreeMap<String, String>,
}

impl Store {
    pub fn new(bridge: Option<Bridge>) -> Self {
        Self {
            section: "general".into(),
            bridge,
            ..Self::default()
        }
    }

    pub fn status(&self) -> Status {
        self.snapshot.status(self.loaded)
    }

    pub fn query(&self) -> &str {
        self.queries.get(&self.page).map_or("", |q| q.trim())
    }

    pub fn set_window_open(&self, open: bool) {
        if let Some(bridge) = &self.bridge {
            bridge.set_window_open(open);
        }
    }

    pub fn send(&mut self, request: Value) {
        match &self.bridge {
            Some(bridge) => bridge.send(request),
            None => self.sent.push(request),
        }
    }

    /// Send a request on the user's behalf; what was said before is out of date.
    pub fn act(&mut self, request: Value, cx: &mut Context<Self>) {
        self.notice = None;
        self.send(request);
        cx.notify();
    }

    pub fn say(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        let text = text.into();
        self.notice = (!text.is_empty()).then_some(Notice { text, error });
        self.notice_count += 1;
        cx.notify();
        if error || self.notice.is_none() {
            return;
        }
        let (count, length) = (self.notice_count, self.notice.as_ref().unwrap().text.len());
        // Long messages (a test's result, what a restore skipped) need reading time.
        let wait = Duration::from_millis(3500 + 60 * length as u64);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                if this.notice_count == count {
                    this.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }

    // Navigation.

    pub fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    pub fn open_section(&mut self, section: &str, cx: &mut Context<Self>) {
        self.page = Page::Settings;
        self.section = section.to_owned();
        // A search would hide the section being opened.
        self.queries.remove(&Page::Settings);
        cx.notify();
    }

    /// Follow a route from the tray, a notification or a second launch.
    pub fn route(&mut self, route: &Route, cx: &mut Context<Self>) {
        let section = match route.page.as_str() {
            "words" => return self.go(Page::Words, cx),
            "commands" => return self.go(Page::Commands, cx),
            "stats" | "updates" | "help" => route.page.as_str(),
            "about" => "updates",
            "settings" => route.section.as_str(),
            _ => return self.go(Page::Dictations, cx),
        };
        if SECTIONS.iter().any(|s| s.0 == section) {
            self.open_section(section, cx);
        } else {
            self.go(Page::Settings, cx);
        }
    }

    // Settings.

    /// A setting as it stands on screen: the unsaved edit, or what is saved.
    pub fn value(&self, key: &str) -> &str {
        self.edits
            .get(key)
            .or_else(|| self.snapshot.field(key).map(|f| &f.value))
            .map_or("", String::as_str)
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.value(key) == "true"
    }

    pub fn edit(&mut self, key: &str, value: String, cx: &mut Context<Self>) {
        let saved = self.snapshot.field(key).map(|f| f.value.as_str());
        if saved == Some(value.as_str()) {
            self.edits.remove(key);
        } else {
            self.edits.insert(key.to_owned(), value);
        }
        cx.notify();
    }

    /// Whether the settings this one depends on make it matter ("a|b=x").
    pub fn applies(&self, field: &Field) -> bool {
        field.needs.is_empty()
            || field
                .needs
                .split('|')
                .any(|need| match need.split_once('=') {
                    Some((key, value)) => self.value(key) == value,
                    None => {
                        self.is_on(need)
                            && self.snapshot.field(need).is_none_or(|f| self.applies(f))
                    }
                })
    }

    pub fn discard(&mut self, cx: &mut Context<Self>) {
        self.edits.clear();
        self.notice = None;
        cx.notify();
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        if self.saving.is_some() || self.snapshot.job.busy || self.edits.is_empty() {
            return;
        }
        let mut changes = Map::new();
        for field in &self.snapshot.settings {
            let Some(edit) = self.edits.get(&field.key) else {
                continue;
            };
            let Some(value) = field.parse(edit) else {
                let text = format!("{} needs a number. Nothing was saved.", field.label);
                return self.say(text, true, cx);
            };
            changes.insert(field.key.clone(), value);
        }
        self.saving = Some(Saving {
            job: String::new(),
            edits: self.edits.clone(),
        });
        self.act(json!({"action": "save_settings", "changes": changes}), cx);
    }

    // The offer to try the faster refiner. It waits for a quiet moment.

    pub fn offers_acceleration(&self) -> bool {
        self.loaded
            && self.snapshot.refiner_offer
            && !self.offer_closed
            && !self.snapshot.recording
            && !self.snapshot.job.busy
            && self.saving.is_none()
            && self.edits.is_empty()
            && self.word.is_none()
            && self.snippet.is_none()
            && self.dictation.is_none()
            && matches!(self.page, Page::Dictations | Page::Settings)
    }

    pub fn answer_offer(&mut self, accept: bool, cx: &mut Context<Self>) {
        if self.offer_closed {
            return;
        }
        self.offer_closed = true;
        if accept {
            self.open_section("refiner", cx);
        }
        self.act(json!({"action": "refiner_offer", "accept": accept}), cx);
    }

    /// Whether closing the window would lose something the user typed.
    pub fn has_drafts(&self) -> bool {
        !self.edits.is_empty()
            || self.word.is_some()
            || self.snippet.is_some()
            || self.dictation.as_ref().is_some_and(|(old, new)| old != new)
    }

    // What the bridge reports.

    pub fn update(&mut self, update: Update, cx: &mut Context<Self>) {
        match update {
            Update::Snapshot(snapshot) => self.take_snapshot(*snapshot, cx),
            Update::Unreachable(reason) => {
                self.loaded = true;
                self.snapshot.connected = false;
                self.snapshot.recording = false;
                self.snapshot.error = reason;
            }
            Update::Reply { request, result } => self.take_reply(&request, result, cx),
        }
        cx.notify();
    }

    fn take_snapshot(&mut self, snapshot: Snapshot, cx: &mut Context<Self>) {
        let job = snapshot.job.clone();
        self.snapshot = snapshot;
        self.loaded = true;
        self.follow_job(&job, cx);
        // Saved elsewhere (the tray, a restore) to what was typed here.
        let settings = &self.snapshot.settings;
        self.edits.retain(|key, value| {
            settings
                .iter()
                .find(|f| f.key == *key)
                .is_some_and(|f| f.value != *value)
        });
    }

    fn follow_job(&mut self, job: &Job, cx: &mut Context<Self>) {
        if job.busy {
            self.watched_job = job.id.clone();
            return;
        }
        if job.id.is_empty() || job.id != self.watched_job {
            return;
        }
        self.watched_job.clear();
        if self.saving.as_ref().is_some_and(|s| s.job == job.id) {
            let saving = self.saving.take().expect("checked above");
            if !job.failed && !job.cancelled {
                self.edits
                    .retain(|key, value| saving.edits.get(key) != Some(value));
            }
        }
        self.say(job.outcome().to_owned(), job.failed, cx);
    }

    fn take_reply(
        &mut self,
        request: &Value,
        result: Result<Value, String>,
        cx: &mut Context<Self>,
    ) {
        let action = request["action"].as_str().unwrap_or("");
        let reply = match result {
            Ok(reply) if reply["ok"].as_bool() == Some(true) => reply,
            failed => {
                match action {
                    "save_settings" => self.saving = None,
                    "save_word" => self.word.iter_mut().for_each(|w| w.saving = false),
                    "save_snippet" => self.snippet.iter_mut().for_each(|s| s.saving = false),
                    _ => {}
                }
                let reason = match failed {
                    Ok(reply) => reply["error"]
                        .as_str()
                        .unwrap_or("That didn't work. Try again.")
                        .to_owned(),
                    Err(reason) => reason,
                };
                return self.say(reason, true, cx);
            }
        };
        if let Some(job) = reply["job_id"].as_str() {
            // Its outcome comes with a later snapshot, even if it ends before one.
            self.watched_job = job.to_owned();
            if action == "save_settings"
                && let Some(saving) = &mut self.saving
            {
                saving.job = job.to_owned();
            }
            return;
        }
        match action {
            "save_word" => self.word = None,
            "save_snippet" => self.snippet = None,
            _ => {}
        }
        let text = match (action, reply["message"].as_str()) {
            ("copy", _) => "Copied.",
            (_, message) => message.unwrap_or(""),
        };
        if !text.is_empty() {
            self.say(text, false, cx);
        }
    }
}
