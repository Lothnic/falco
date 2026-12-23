//! Settings: an index of sections, and the fields of the one that is open.
use crate::model::{Field, Kind, matches};
use crate::store::{SECTIONS, section_title};
use crate::theme::tokens;
use crate::ui::{BOLD, SEMIBOLD, empty, heading, hint, icon_button, pressable, rule, small};
use crate::window::{Control, Dashboard};
use gpui::{AnyElement, Context, KeyDownEvent, Role, Window, div, prelude::*, px};
use gpui_component::button::Button;
use gpui_component::input::Input;
use gpui_component::select::Select;
use gpui_component::switch::Switch;
use gpui_component::{Disableable as _, IconName};
use serde_json::json;

/// "Ctrl+Alt+V" for a key press, None while only modifiers are held or for a
/// combination the service can't listen for.
pub fn shortcut(event: &KeyDownEvent) -> Option<String> {
    let (key, held) = (&event.keystroke.key, &event.keystroke.modifiers);
    let letter = key.len() == 1 && key.as_bytes()[0].is_ascii_alphabetic();
    let function = key
        .strip_prefix('f')
        .and_then(|n| n.parse::<u8>().ok())
        .is_some_and(|n| (1..=12).contains(&n));
    if !(letter || function) || !(held.control || held.alt || held.shift || held.platform) {
        return None;
    }
    // A letter with Shift alone is a capital letter, not a shortcut.
    if letter && !(held.control || held.alt || held.platform) {
        return None;
    }
    let mut parts = Vec::new();
    for (on, name) in [
        (held.control, "Ctrl"),
        (held.alt, "Alt"),
        (held.shift, "Shift"),
        (held.platform, "Super"),
    ] {
        if on {
            parts.push(name.to_owned());
        }
    }
    parts.push(key.to_uppercase());
    Some(parts.join("+"))
}

impl Dashboard {
    pub(crate) fn settings_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let store = self.store.read(cx);
        if !store.loaded {
            return div().into_any_element();
        }
        let query = store.query().to_owned();
        let section = store.section.clone();
        let fields: Vec<Field> = store
            .snapshot
            .settings
            .iter()
            .filter(|f| {
                if query.is_empty() {
                    f.section == section && store.applies(f)
                } else {
                    let about = section_title(&f.section);
                    matches(&query, &[&f.label, &f.hint, &f.group, about])
                }
            })
            .cloned()
            .collect();
        let narrow = Self::is_narrow(window);

        let index = div()
            .id("sections")
            .role(Role::TabList)
            .w(px(if narrow { 164. } else { 180. }))
            .flex_shrink_0()
            .h_full()
            .overflow_y_scroll()
            .pb(px(24.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(SECTIONS.map(|(id, title)| {
                let on = query.is_empty() && id == section;
                let edited = store
                    .snapshot
                    .settings
                    .iter()
                    .any(|f| f.section == id && store.edits.contains_key(&f.key));
                pressable(id, title, t.ground, t.ink)
                    .role(Role::Tab)
                    .aria_selected(on)
                    .px(px(12.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .font_weight(if on { BOLD } else { SEMIBOLD })
                    .text_color(if on { t.ink } else { t.muted })
                    .when(on, |el| el.bg(t.hover))
                    .hover(|s| s.text_color(t.ink))
                    .when(id == "stats", |el| el.mt(px(14.)))
                    .child(title)
                    .when(edited, |el| {
                        el.child(div().size(px(6.)).rounded(px(3.)).bg(t.ink))
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        this.store
                            .update(cx, |store, cx| store.open_section(id, cx));
                    }))
            }));

        let content = if !query.is_empty() && fields.is_empty() {
            empty(
                format!("No setting matches “{query}”"),
                "Try another word, or browse the sections on the left.",
                t,
            )
            .into_any_element()
        } else if query.is_empty() && section == "help" {
            self.help(cx)
        } else {
            let mut page = div().flex().flex_col().gap(px(36.));
            if query.is_empty() && section == "stats" {
                page = page.child(self.usage(cx));
            }
            if query.is_empty() && section == "updates" {
                page = page.child(self.versions(cx));
            }
            for group in fields.chunk_by(|a, b| a.section == b.section && a.group == b.group) {
                let first = &group[0];
                let title = match query.is_empty() {
                    true => first.group.clone(),
                    false if first.group == section_title(&first.section) => first.group.clone(),
                    false => format!("{}: {}", section_title(&first.section), first.group),
                };
                page = page.child(
                    div()
                        .child(heading(title))
                        .child(div().h(px(8.)))
                        .children(group.iter().map(|field| self.field(field, narrow, cx))),
                );
            }
            if query.is_empty() {
                page = page.children(self.section_actions(&section, cx));
                if section == "updates" {
                    page = page.child(self.backups(cx));
                }
            }
            page.into_any_element()
        };
        div()
            .size_full()
            .flex()
            .pl(px(if narrow { 12. } else { 24. }))
            .child(index)
            .child(div().flex_1().min_w_0().h_full().child(self.scroller(
                "settings",
                div().pt(px(4.)).child(content),
                window,
            )))
            .into_any_element()
    }

    fn field(&self, field: &Field, narrow: bool, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let store = self.store.read(cx);
        let value = store.value(&field.key).to_owned();
        let edited = store.edits.contains_key(&field.key);
        let locked = store.saving.is_some();
        let key = field.key.clone();
        let width = if narrow { 190. } else { 230. };
        let control = match (field.kind, self.controls.get(&field.key)) {
            (Kind::Bool, _) => Switch::new(gpui::SharedString::from(key.clone()))
                .checked(value == "true")
                .disabled(locked)
                .accessibility_label(field.label.clone())
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    this.store
                        .update(cx, |store, cx| store.edit(&key, on.to_string(), cx));
                }))
                .into_any_element(),
            (Kind::Shortcut, _) => self.shortcut_control(field, &value, locked, cx),
            (_, Some(Control::Choice(select, _))) => div()
                .w(px(width))
                .child(
                    Select::new(select)
                        .disabled(locked)
                        .accessibility_label(field.label.clone()),
                )
                .into_any_element(),
            (_, Some(Control::Text(input))) => div()
                .w(px(if field.datatype == "str" { width } else { 96. }))
                .child(
                    Input::new(input)
                        .disabled(locked)
                        .aria_label(field.label.clone()),
                )
                .into_any_element(),
            _ => div().into_any_element(),
        };
        div()
            .id(gpui::SharedString::from(format!("field-{}", field.key)))
            .child(rule(t))
            .child(
                div()
                    .py(px(12.))
                    .min_h(px(60.))
                    .flex()
                    .items_center()
                    .gap(px(24.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(if edited { BOLD } else { SEMIBOLD })
                                    .line_height(px(22.))
                                    .child(field.label.clone()),
                            )
                            .when(!field.hint.is_empty(), |el| {
                                el.child(hint(field.hint.clone(), t))
                            }),
                    )
                    .child(div().flex_shrink_0().child(control)),
            )
            .into_any_element()
    }

    /// A shortcut is set by pressing it.
    fn shortcut_control(
        &self,
        field: &Field,
        value: &str,
        locked: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let key = field.key.clone();
        if self.recorder.as_ref() == Some(&key) {
            return div()
                .id("shortcut-recorder")
                .role(Role::TextInput)
                .aria_label(format!("Press the keys for {}", field.label))
                .track_focus(&self.recorder_focus)
                .key_context("ShortcutRecorder")
                .h(px(32.))
                .px(px(12.))
                .flex()
                .items_center()
                .rounded(px(8.))
                .border_2()
                .border_color(t.ink)
                .text_size(px(15.))
                .child("Press the keys, or Esc")
                .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    cx.stop_propagation();
                    let chosen = match event.keystroke.key.as_str() {
                        "escape" => None,
                        _ => match shortcut(event) {
                            Some(combo) => Some(combo),
                            None => return,
                        },
                    };
                    this.recorder = None;
                    window.focus(&this.focus, cx);
                    if let Some(combo) = chosen {
                        this.store
                            .update(cx, |store, cx| store.edit(&key, combo, cx));
                    }
                    cx.notify();
                }))
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.recorder = None;
                    cx.notify();
                }))
                .into_any_element();
        }
        let (record, clear) = (key.clone(), key);
        div()
            .flex()
            .items_center()
            .gap(px(4.))
            .when(!value.is_empty(), |el| {
                el.child(
                    icon_button("clear-shortcut", IconName::Close, "Turn this shortcut off")
                        .disabled(locked)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.store
                                .update(cx, |store, cx| store.edit(&clear, String::new(), cx));
                        })),
                )
            })
            .child(
                Button::new(gpui::SharedString::from(format!("record-{record}")))
                    .outline()
                    .disabled(locked)
                    .label(if value.is_empty() {
                        "Set shortcut".to_owned()
                    } else {
                        value.replace('+', " + ")
                    })
                    .accessibility_label(format!("{}: {value}. Change", field.label))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.recorder = Some(record.clone());
                        window.focus(&this.recorder_focus, cx);
                        cx.notify();
                    })),
            )
            .into_any_element()
    }

    /// Things to do in a section, besides changing its settings.
    fn section_actions(&self, section: &str, cx: &Context<Self>) -> Option<AnyElement> {
        let t = tokens(cx);
        let store = self.store.read(cx);
        let idle = !store.snapshot.job.busy && store.saving.is_none();
        let access = store.snapshot.typing_access;
        type Row = (&'static str, &'static str, &'static str, serde_json::Value);
        let rows: Vec<Row> = match section {
            "general" => vec![(
                "Test the dictation keys",
                "Dictation pauses for ten seconds while you try the saved keys.",
                "Test keys",
                json!({"action": "hotkey_test"}),
            )],
            "speech" => vec![(
                "Models on this computer",
                "Downloads anything your saved choices still need.",
                "Download",
                json!({"action": "download_models"}),
            )],
            "audio" => vec![(
                "Test the microphone",
                "Listens for three seconds and says whether it heard you.",
                "Test microphone",
                json!({"action": "microphone_test"}),
            )],
            "advanced" => vec![
                (
                    "Typing access",
                    if access {
                        "Installed. Repair it if keys aren't heard or text isn't typed."
                    } else {
                        "Some desktops need this so Falco can hear the key and type. Your desktop asks for an administrator."
                    },
                    if access { "Repair" } else { "Set up" },
                    json!({"action": "setup_keyboard"}),
                ),
                (
                    "Restart dictation",
                    "Reloads the speech model and the refiner.",
                    "Restart",
                    json!({"action": "restart_service"}),
                ),
                (
                    "Clear the log",
                    "The log helps find problems. It has no dictated text unless you turned that on.",
                    "Clear log",
                    json!({"action": "clear_log", "confirmed": true}),
                ),
            ],
            _ => return None,
        };
        Some(
            div()
                .child(heading(if section == "advanced" {
                    "Maintenance"
                } else {
                    "Check"
                }))
                .child(div().h(px(8.)))
                .children(rows.into_iter().map(|(title, detail, verb, request)| {
                    div().child(rule(t)).child(
                        div()
                            .py(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(24.))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .font_weight(SEMIBOLD)
                                            .line_height(px(22.))
                                            .child(title),
                                    )
                                    .child(hint(detail, t)),
                            )
                            .child(small(verb, verb).disabled(!idle).on_click(
                                cx.listener(move |this, _, _, cx| this.act(request.clone(), cx)),
                            )),
                    )
                }))
                .into_any_element(),
        )
    }
}
