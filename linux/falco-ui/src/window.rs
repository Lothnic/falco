//! The dashboard window: the voice panel, the four pages and what floats over them.
use crate::model::{Choice, Kind, Snippet, Status, Word, plural};
use crate::store::{Confirm, Editor, Page, Store};
use crate::theme::{self, Tokens, accent, on_accent, tokens};
use crate::ui::{BOLD, SEMIBOLD, keycap, mark, mix, pressable};
use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, Decorations, Div, Entity, FocusHandle, Hsla,
    KeyBinding, MouseButton, Role, ScrollHandle, SharedString, Stateful, Subscription, Task,
    TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions, actions, div, prelude::*,
    px, relative, size,
};
use gpui_base::motion::spring;
use gpui_component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_component::dialog::{DialogButtonProps, DialogId};
use gpui_component::input::{Input, InputEvent, InputState, TextareaState};
use gpui_component::select::{SearchableVec, SelectEvent, SelectItem, SelectState};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Root, Sizable as _, TitleBar, WindowExt as _,
    window_corner_radii, window_paddings,
};
use serde_json::json;
use std::collections::HashMap;

actions!(
    falco,
    [
        ShowDictations,
        ShowWords,
        ShowCommands,
        ShowSettings,
        Find,
        Save,
        Back
    ]
);

/// Below this width the voice panel and the settings index take less room.
const NARROW: f32 = 1000.;

pub type ChoiceList = SearchableVec<Choice>;

impl SelectItem for Choice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.label.clone().into()
    }
    fn value(&self) -> &String {
        &self.value
    }
}

/// The control behind one setting.
pub enum Control {
    Text(Entity<InputState>),
    Choice(Entity<SelectState<ChoiceList>>, Vec<Choice>),
}

pub struct Dashboard {
    pub store: Entity<Store>,
    pub focus: FocusHandle,
    pub search: Entity<InputState>,
    pub first: Entity<InputState>,
    pub second: Entity<InputState>,
    pub snippet_phrase: Entity<InputState>,
    pub snippet_text: Entity<TextareaState>,
    pub dictation: Entity<TextareaState>,
    pub controls: HashMap<String, Control>,
    /// The shortcut setting waiting for a key press.
    pub recorder: Option<String>,
    pub recorder_focus: FocusHandle,
    pub scroll: ScrollHandle,
    /// The page and section the scroll position belongs to.
    place: (Page, String),
    offer: Option<DialogId>,
    subscriptions: Vec<Subscription>,
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("ctrl-1", ShowDictations, None),
        KeyBinding::new("ctrl-2", ShowWords, None),
        KeyBinding::new("ctrl-3", ShowCommands, None),
        KeyBinding::new("ctrl-4", ShowSettings, None),
        KeyBinding::new("ctrl-,", ShowSettings, None),
        KeyBinding::new("ctrl-f", Find, None),
        KeyBinding::new("ctrl-s", Save, None),
        KeyBinding::new("escape", Back, Some("Falco")),
    ]);
}

pub fn options(cx: &App) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(1140.), px(820.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Falco".into()),
            ..Default::default()
        }),
        // Room for the frame and shadow a client-decorated window draws itself.
        window_min_size: Some(size(px(900.), px(640.))),
        app_id: Some("dev.lothnic.falco".into()),
        ..Default::default()
    }
}

/// The desktop leaves the title bar and window buttons to the app, as GNOME
/// does on Wayland.
fn draws_own_frame(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { .. })
}

/// Called as the window closes. Unsaved edits wait in the background for it to
/// open again; without any, Falco's window is finished.
pub fn closing(store: &Entity<Store>, cx: &mut App) {
    if store.read(cx).has_drafts() {
        store.read(cx).set_window_open(false);
    } else {
        cx.quit();
    }
}

/// Open the window on *store*, which may hold drafts from an earlier window.
pub fn open(store: Entity<Store>, cx: &mut App) -> Task<anyhow::Result<WindowHandle<Root>>> {
    cx.open_window(options(cx), |window, cx| root(store, window, cx))
}

pub fn root(store: Entity<Store>, window: &mut Window, cx: &mut App) -> Entity<Root> {
    let dashboard = cx.new(|cx| Dashboard::new(store, window, cx));
    cx.new(|cx| Root::new(dashboard, window, cx))
}

impl Dashboard {
    pub fn new(store: Entity<Store>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = |hint: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(hint))
        };
        let search = cx.new(|cx| InputState::new(window, cx).clean_on_escape());
        let first = input("As it should be written", window, cx);
        let second = input("gem in eye, jem a nigh", window, cx);
        let snippet_phrase = input("my address", window, cx);
        let snippet_text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .placeholder("The text Falco should type")
        });
        let dictation = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 14));

        let mut subscriptions = vec![
            cx.observe_in(&store, window, |this, _, window, cx| {
                this.follow_store(window, cx);
                cx.notify();
            }),
            cx.subscribe_in(&search, window, |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value().to_string();
                    this.store.update(cx, |store, cx| {
                        let page = store.page;
                        store.queries.insert(page, query);
                        cx.notify();
                    });
                }
            }),
            cx.subscribe_in(&dictation, window, |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    this.store.update(cx, |store, _| {
                        if let Some((_, copy)) = &mut store.dictation {
                            *copy = text;
                        }
                    });
                }
            }),
            cx.subscribe_in(&snippet_text, window, |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = input.read(cx).value().to_string();
                    this.store.update(cx, |store, cx| {
                        store
                            .snippet
                            .iter_mut()
                            .for_each(|s| s.second = text.clone());
                        cx.notify();
                    });
                }
            }),
        ];
        for (input, field) in [(&first, 0), (&second, 1), (&snippet_phrase, 2)] {
            subscriptions.push(
                cx.subscribe_in(
                    input,
                    window,
                    move |this, input, event, _, cx| match event {
                        InputEvent::Change => {
                            let text = input.read(cx).value().to_string();
                            this.store.update(cx, |store, cx| {
                                match (field, &mut store.word, &mut store.snippet) {
                                    (0, Some(word), _) => word.first = text,
                                    (1, Some(word), _) => word.second = text,
                                    (2, _, Some(snippet)) => snippet.first = text,
                                    _ => {}
                                }
                                cx.notify();
                            });
                        }
                        InputEvent::PressEnter { .. } if field < 2 => this.save_word(cx),
                        _ => {}
                    },
                ),
            );
        }
        subscriptions.push(cx.observe_window_appearance(window, |this, window, cx| {
            this.follow_theme(window, cx);
        }));

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            place: (Page::Dictations, String::new()),
            store,
            focus,
            search,
            first,
            second,
            snippet_phrase,
            snippet_text,
            dictation,
            controls: HashMap::new(),
            recorder: None,
            recorder_focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            offer: None,
            subscriptions,
        };
        this.restore_drafts(window, cx);
        this.sync_place(window, cx);
        // Dialogs belong to the window's root, which doesn't exist until this returns.
        cx.defer_in(window, |this, window, cx| this.follow_store(window, cx));
        this.sync_controls(window, cx);
        this
    }

    /// Put drafts from an earlier window back into the inputs.
    fn restore_drafts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (word, snippet, dictation) = {
            let store = self.store.read(cx);
            (
                store.word.clone(),
                store.snippet.clone(),
                store.dictation.clone(),
            )
        };
        if let Some(word) = word {
            self.first
                .update(cx, |s, cx| s.set_value(word.first, window, cx));
            self.second
                .update(cx, |s, cx| s.set_value(word.second, window, cx));
        }
        if let Some(snippet) = snippet {
            self.snippet_phrase
                .update(cx, |s, cx| s.set_value(snippet.first, window, cx));
            self.snippet_text
                .update(cx, |s, cx| s.set_value(snippet.second, window, cx));
        }
        if let Some((_, copy)) = dictation {
            self.dictation
                .update(cx, |s, cx| s.set_value(copy, window, cx));
        }
    }

    fn sync_place(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (page, query) = {
            let store = self.store.read(cx);
            (
                store.page,
                store.queries.get(&store.page).cloned().unwrap_or_default(),
            )
        };
        self.search.update(cx, |search, cx| {
            search.set_placeholder(page.search_hint(), window, cx);
            if search.value() != query.as_str() {
                search.set_value(query, window, cx);
            }
        });
    }

    /// An unsaved choice shows too, so it can be judged before it is saved.
    fn follow_theme(&self, window: &Window, cx: &mut Context<Self>) {
        let choice = self.store.read(cx).value("window_theme").to_owned();
        theme::follow(&choice, window, cx);
    }

    fn follow_store(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_theme(window, cx);
        let place = {
            let store = self.store.read(cx);
            (store.page, store.section.clone())
        };
        if place != self.place {
            self.place = place;
            self.recorder = None;
            self.scroll.set_offset(Default::default());
            self.sync_place(window, cx);
        }
        self.sync_controls(window, cx);
        self.follow_offer(window, cx);
    }

    /// Keep each setting's control on the value it stands for.
    fn sync_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fields: Vec<_> = {
            let store = self.store.read(cx);
            store
                .snapshot
                .settings
                .iter()
                .filter(|f| matches!(f.kind, Kind::Text | Kind::Choice))
                .map(|f| (f.clone(), store.value(&f.key).to_owned()))
                .collect()
        };
        for (field, value) in fields {
            let key = field.key.clone();
            match self.controls.get_mut(&key) {
                Some(Control::Text(input)) => {
                    if input.read(cx).value() != value.as_str() {
                        input.update(cx, |input, cx| input.set_value(value, window, cx));
                    }
                }
                Some(Control::Choice(select, choices)) => {
                    let relisted = *choices != field.choices;
                    if relisted {
                        *choices = field.choices.clone();
                    }
                    if relisted || select.read(cx).selected_value() != Some(&value) {
                        select.update(cx, |select, cx| {
                            if relisted {
                                select.set_items(SearchableVec::new(field.choices), window, cx);
                            }
                            select.set_selected_value(&value, window, cx);
                        });
                    }
                }
                None => {
                    let control = if field.kind == Kind::Choice {
                        let choices = field.choices.clone();
                        let long = choices.len() > 12;
                        let select = cx.new(|cx| {
                            let list = SearchableVec::new(field.choices);
                            let mut select =
                                SelectState::new(list, None, window, cx).searchable(long);
                            select.set_selected_value(&value, window, cx);
                            select
                        });
                        self.subscriptions.push(cx.subscribe_in(
                            &select,
                            window,
                            move |this, _, event: &SelectEvent<ChoiceList>, _, cx| {
                                let SelectEvent::Confirm(Some(value)) = event else {
                                    return;
                                };
                                this.store
                                    .update(cx, |store, cx| store.edit(&key, value.clone(), cx));
                            },
                        ));
                        Control::Choice(select, choices)
                    } else {
                        let input =
                            cx.new(|cx| InputState::new(window, cx).default_value(value.clone()));
                        self.subscriptions.push(cx.subscribe_in(
                            &input,
                            window,
                            move |this, input, event, _, cx| match event {
                                InputEvent::Change => {
                                    let value = input.read(cx).value().to_string();
                                    this.store
                                        .update(cx, |store, cx| store.edit(&key, value, cx));
                                }
                                InputEvent::PressEnter { .. } => {
                                    this.store.update(cx, |store, cx| store.save(cx));
                                }
                                _ => {}
                            },
                        ));
                        Control::Text(input)
                    };
                    self.controls.insert(field.key, control);
                }
            }
        }
    }

    // Dialogs.

    pub fn confirm(&mut self, ask: Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (store, request) = (store.clone(), ask.request.clone());
            dialog
                .confirm()
                .title(ask.title.clone())
                .description(ask.detail.clone())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(ask.verb)
                        .ok_variant(if ask.danger {
                            ButtonVariant::Danger
                        } else {
                            ButtonVariant::Primary
                        })
                        .cancel_text("Cancel")
                        .show_cancel(true),
                )
                .on_ok(move |_, _, cx| {
                    store.update(cx, |store, cx| store.act(request.clone(), cx));
                    true
                })
        });
    }

    /// Show the offer while it applies, and take it away when it no longer does.
    fn follow_offer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.store.read(cx).offers_acceleration();
        if !wanted {
            if let Some(id) = self.offer.take() {
                window.close_dialog_by_id(id, cx);
            }
            return;
        }
        if self.offer.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let store = self.store.clone();
        self.offer = Some(window.open_dialog(cx, move |dialog, _, cx| {
            let t = tokens(cx);
            let answer = |accept: bool| {
                let store = store.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    store.update(cx, |store, cx| store.answer_offer(accept, cx));
                    true
                }
            };
            let (yes, no) = (answer(true), answer(false));
            dialog
                .title("Try faster refinement?")
                .close_button(false)
                .overlay_closable(false)
                .w(px(500.))
                // Enter and Escape both decline: only the button downloads anything.
                .button_props(
                    DialogButtonProps::default()
                        .on_ok(answer(false))
                        .on_cancel(answer(false)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .text_size(px(15.))
                        .line_height(relative(1.45))
                        .child(
                            "A small extra model helps Falco clean up your text sooner. \
                             It is a single 215 MB download and runs on this computer.",
                        )
                        .child(div().text_color(t.muted).child(
                            "In our test on an RTX 4060, refinement took 32% less time. On other \
                             hardware it may help less, or be slower. You can turn it off again \
                             in Settings, under Refiner.",
                        )),
                )
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(Button::new("offer-no").label("Not now").outline().on_click(
                            move |event, window, cx| {
                                no(event, window, cx);
                            },
                        ))
                        .child(
                            Button::new("offer-yes")
                                .label("Download and turn on")
                                .primary()
                                .on_click(move |event, window, cx| {
                                    yes(event, window, cx);
                                }),
                        ),
                )
        }));
    }

    // Words and snippets.

    pub fn edit_word(&mut self, word: Option<Word>, window: &mut Window, cx: &mut Context<Self>) {
        let editor = word.map_or_else(Editor::default, |w| Editor {
            old: Some(w.word.clone()),
            first: w.word,
            second: w.phrases.join(", "),
            saving: false,
        });
        self.store.update(cx, |store, cx| {
            store.word = Some(editor);
            cx.notify();
        });
        self.restore_drafts(window, cx);
        self.first.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn edit_snippet(
        &mut self,
        snippet: Option<Snippet>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = snippet.map_or_else(Editor::default, |s| Editor {
            old: Some(s.phrase.clone()),
            first: s.phrase,
            second: s.text,
            saving: false,
        });
        self.store.update(cx, |store, cx| {
            store.snippet = Some(editor);
            cx.notify();
        });
        self.restore_drafts(window, cx);
        self.snippet_phrase
            .update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn save_word(&mut self, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            let Some(word) = store.word.as_mut().filter(|w| !w.saving) else {
                return;
            };
            if word.first.trim().is_empty() {
                return store.say("Write the word first.", true, cx);
            }
            word.saving = true;
            let phrases: Vec<_> = word
                .second
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect();
            let request = json!({"action": "save_word", "word": word.first.trim(),
                                 "phrases": phrases, "old": word.old});
            store.act(request, cx);
        });
    }

    pub fn save_snippet(&mut self, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            let Some(snippet) = store.snippet.as_mut().filter(|s| !s.saving) else {
                return;
            };
            if snippet.first.trim().is_empty() || snippet.second.trim().is_empty() {
                return store.say("Write both what you say and what Falco types.", true, cx);
            }
            snippet.saving = true;
            let request = json!({"action": "save_snippet", "phrase": snippet.first.trim(),
                                 "text": snippet.second, "old": snippet.old});
            store.act(request, cx);
        });
    }

    pub fn edit_dictation(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.dictation = Some((text.clone(), text));
            cx.notify();
        });
        self.restore_drafts(window, cx);
        self.dictation
            .update(cx, |input, cx| input.focus(window, cx));
    }

    // Keyboard.

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| store.go(page, cx));
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            if store.notice.is_some() {
                return store.dismiss(cx);
            }
            let page = store.page;
            if store.queries.remove(&page).is_some_and(|q| !q.is_empty()) {
                cx.notify();
            }
        });
        self.sync_place(window, cx);
    }

    // Drawing.

    pub fn is_narrow(window: &Window) -> bool {
        let frame = window_paddings(window);
        window.viewport_size().width - frame.left - frame.right < px(NARROW)
    }

    fn voice_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx);
        let store = self.store.read(cx);
        let (status, shot) = (store.status(), &store.snapshot);
        let live = status == Status::Listening;
        let toggles = shot.field("mode").is_some_and(|f| f.value == "toggle");
        let key = shot.hotkey.as_str();
        let toggle_key = shot.toggle_hotkey.as_str();
        let (title, detail): (&'static str, String) = match status {
            Status::Connecting => ("Connecting", "Looking for Falco.".into()),
            Status::Missing => ("Not running", shot.error.clone()),
            Status::Off => ("Dictation is off", "Your key does nothing for now.".into()),
            Status::Listening if toggles || key.is_empty() => {
                ("Listening", "Press again when you're done.".into())
            }
            Status::Listening => ("Listening", format!("Let go of {key} when you're done.")),
            Status::Ready if key.is_empty() && toggle_key.is_empty() => {
                ("No key set", "Choose a key to dictate with.".into())
            }
            Status::Ready if key.is_empty() => (
                "Press and speak",
                format!("Press {toggle_key} again to finish."),
            ),
            Status::Ready if toggles => {
                ("Press and speak", format!("Press {key} again to finish."))
            }
            Status::Ready if !toggle_key.is_empty() => (
                "Hold and speak",
                format!("Or press {toggle_key} to start, and again to finish."),
            ),
            Status::Ready => ("Hold and speak", "Let go to finish.".into()),
        };
        let cap = match (key.is_empty(), toggle_key.is_empty()) {
            (false, _) => key.to_owned(),
            (true, false) => toggle_key.to_owned(),
            _ => "Set a key".to_owned(),
        };
        let working = matches!(status, Status::Ready | Status::Listening);
        let refiner = match (shot.refiner, shot.refiner_installed) {
            (false, _) => "Off",
            (true, true) => "On",
            (true, false) => "Not downloaded",
        };
        let facts: Vec<(&'static str, &'static str, String)> = [
            ("Microphone", "audio", shot.value_label("mic")),
            ("Speech model", "speech", shot.value_label("model")),
            ("Language", "speech", shot.value_label("language")),
            ("Refiner", "refiner", refiner),
        ]
        .into_iter()
        .filter(|f| !f.2.is_empty() && store.loaded && !shot.settings.is_empty())
        .map(|(label, section, value)| (label, section, value.to_owned()))
        .collect();
        let version = shot.version.clone();
        let narrow = Self::is_narrow(window);
        let radii = window_corner_radii(window, cx);

        let held = spring(
            "voice-live",
            live as u8 as f32,
            cx.theme().motion_tokens().spring_move,
            window,
            cx,
        );
        let ink = mix(t.ink, on_accent(), held);
        let muted = mix(t.muted, gpui::rgb(theme::ON_ACCENT_MUTED), held);
        let line = mix(t.line, gpui::rgb(theme::ACCENT_LINE), held);
        let ground = mix(t.panel, accent(), held);

        div()
            .id("voice")
            .role(Role::Complementary)
            .aria_label("Dictation status")
            .w(px(if narrow { 224. } else { 272. }))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .px(px(if narrow { 20. } else { 28. }))
            .pt(px(24.))
            .pb(px(20.))
            .bg(ground)
            .rounded_tl(radii.top_left)
            .rounded_bl(radii.bottom_left)
            .text_color(ink)
            .child(
                div()
                    .id("falco-name")
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .when(draws_own_frame(window), |el| {
                        el.on_mouse_down(MouseButton::Left, |event, window, _| {
                            if event.click_count == 2 {
                                window.zoom_window();
                            } else {
                                window.start_window_move();
                            }
                        })
                    })
                    .child(mark(ink))
                    .child(
                        div()
                            .text_size(px(19.))
                            .line_height(px(24.))
                            .font_weight(BOLD)
                            .child("Falco"),
                    ),
            )
            .child(
                pressable("dictation-key", "Change the dictation key", ground, ink)
                    .mt(px(28.))
                    .rounded(px(16.))
                    .when(!working, |el| el.opacity(0.45))
                    .child(keycap(&cap, held, px(116.)))
                    .on_click(open_section("general", cx)),
            )
            .child(
                div()
                    .id("voice-state")
                    .role(Role::Status)
                    .aria_label(title)
                    .mt(px(20.))
                    .text_size(px(24.))
                    .line_height(px(30.))
                    .font_weight(BOLD)
                    .child(title),
            )
            .child(
                div()
                    .mt(px(4.))
                    .text_size(px(15.))
                    .line_height(relative(1.4))
                    .text_color(muted)
                    .child(detail),
            )
            .when(status == Status::Off, |el| {
                el.child(
                    Button::new("turn-on")
                        .label("Turn on")
                        .primary()
                        .mt(px(16.))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.act(json!({"action": "start_service"}), cx)
                        })),
                )
            })
            .child(
                div()
                    .mt(px(24.))
                    .mx(px(-8.))
                    .flex()
                    .flex_col()
                    .children(facts.into_iter().map(|(label, section, value)| {
                        pressable(label, format!("{label}: {value}. Change"), ground, ink)
                            .px(px(8.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .hover(|s| s.bg(line))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(18.))
                                    .text_color(muted)
                                    .child(label),
                            )
                            .child(div().line_height(px(20.)).truncate().child(value))
                            .on_click(open_section(section, cx))
                    })),
            )
            .child(div().flex_1().min_h(px(16.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(13.))
                    .text_color(muted)
                    .child(if version.is_empty() {
                        String::new()
                    } else {
                        format!("Version {version}")
                    })
                    .when(status == Status::Ready, |el| {
                        el.child(
                            Button::new("turn-off")
                                .label("Turn off")
                                .ghost()
                                .small()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.act(json!({"action": "stop_service"}), cx)
                                })),
                        )
                    }),
            )
    }

    pub fn act(&mut self, request: serde_json::Value, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| store.act(request, cx));
    }

    /// The strip that holds the window buttons, where the desktop draws none.
    fn title_strip(&self, window: &Window, cx: &Context<Self>) -> Option<TitleBar> {
        let store = self.store.clone();
        draws_own_frame(window).then(|| {
            TitleBar::new()
                .bg(gpui::transparent_black())
                .border_b_0()
                .text_color(tokens(cx).muted)
                .on_close_window(move |_, window, cx| {
                    closing(&store, cx);
                    window.remove_window();
                })
        })
    }

    fn header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = tokens(cx);
        let current = self.store.read(cx).page;
        let wide = if Self::is_narrow(window) { 200. } else { 260. };
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(px(16.))
            .h(px(if draws_own_frame(window) { 48. } else { 72. }))
            .px(px(if Self::is_narrow(window) { 24. } else { 36. }))
            .child(
                div()
                    .id("tabs")
                    .role(Role::TabList)
                    .flex()
                    .gap(px(4.))
                    .ml(px(-12.))
                    .children(Page::ALL.map(|page| {
                        let on = page == current;
                        pressable(page.title(), page.title(), t.ground, t.ink)
                            .role(Role::Tab)
                            .aria_selected(on)
                            .px(px(12.))
                            .py(px(7.))
                            .rounded(px(8.))
                            .text_size(px(16.))
                            .line_height(px(22.))
                            .font_weight(if on { BOLD } else { SEMIBOLD })
                            .text_color(if on { t.ink } else { t.muted })
                            .when(on, |el| el.bg(t.hover))
                            .hover(|s| s.text_color(t.ink))
                            .child(page.title())
                            .on_click(cx.listener(move |this, _, _, cx| this.show(page, cx)))
                    })),
            )
            .child(
                div().w(px(wide)).child(
                    Input::new(&self.search)
                        .aria_label(current.search_hint())
                        .cleanable(true)
                        .prefix(
                            Icon::new(IconName::Search)
                                .small()
                                .text_color(Hsla::from(t.muted)),
                        ),
                ),
            )
    }

    /// The bar at the bottom: work under way, unsaved changes, or what just happened.
    fn bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = tokens(cx);
        let store = self.store.read(cx);
        let job = &store.snapshot.job;
        let changes = store.edits.len();
        let text = |text: String| {
            div()
                .flex_1()
                .min_w_0()
                .line_height(relative(1.35))
                .child(text)
        };
        let row = || div().flex().items_center().gap(px(10.));
        let notice = store.notice.clone().map(|notice| {
            row()
                .id("notice")
                .role(if notice.error {
                    Role::Alert
                } else {
                    Role::Status
                })
                .aria_label(notice.text.clone())
                .when(notice.error, |el| {
                    el.child(Icon::new(IconName::CircleAlert).text_color(Hsla::from(t.bar_ink)))
                })
                .child(text(notice.text))
                .child(
                    on_bar("dismiss", "Dismiss", false, t)
                        .px(px(7.))
                        .child(Icon::new(IconName::Close).small())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.store.update(cx, |store, cx| store.dismiss(cx))
                        })),
                )
        });
        let work = if job.busy {
            let share = job.progress.min(100) as f32 / 100.;
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(row().child(text(job.message.clone())).when(
                        job.cancellable && !job.cancelled,
                        |el| {
                            el.child(
                                on_bar("cancel-job", "Cancel", false, t)
                                    .child("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.act(json!({"action": "cancel_job"}), cx)
                                    })),
                            )
                        },
                    ))
                    .child(
                        div()
                            .id("progress")
                            .role(Role::ProgressIndicator)
                            .aria_label(job.message.clone())
                            .aria_min_numeric_value(0.)
                            .aria_max_numeric_value(100.)
                            .aria_numeric_value(job.progress as f64)
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(mix(t.bar, t.bar_ink, 0.25))
                            .child(
                                div()
                                    .h_full()
                                    .rounded(px(2.))
                                    .w(relative(share.max(0.02)))
                                    .bg(t.bar_ink),
                            ),
                    )
                    .into_any_element(),
            )
        } else if changes > 0 {
            let saving = store.saving.is_some();
            let label = if saving {
                "Saving".to_owned()
            } else {
                format!("{} not saved", plural(changes, "change", "changes"))
            };
            Some(
                row()
                    .min_h(px(34.))
                    .child(text(label))
                    .when(!saving, |el| {
                        el.child(
                            on_bar("discard", "Discard", false, t)
                                .child("Discard")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.store.update(cx, |store, cx| store.discard(cx))
                                })),
                        )
                        .child(
                            on_bar("save", "Save", true, t)
                                .child("Save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.store.update(cx, |store, cx| store.save(cx))
                                })),
                        )
                    })
                    .into_any_element(),
            )
        } else {
            None
        };
        if work.is_none() && notice.is_none() {
            return None;
        }
        Some(
            div()
                .absolute()
                .bottom(px(20.))
                .left_0()
                .right_0()
                .px(px(24.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .occlude()
                        .w_full()
                        .max_w(px(560.))
                        .pl(px(18.))
                        .pr(px(10.))
                        .py(px(10.))
                        .rounded(px(14.))
                        .bg(t.bar)
                        .text_color(t.bar_ink)
                        .shadow_lg()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .children(notice)
                        .children(work),
                )
                .into_any_element(),
        )
    }
}

/// A button on the floating bar, solid when it is the one to press.
fn on_bar(id: &'static str, label: &'static str, main: bool, t: &Tokens) -> Stateful<Div> {
    let (fill, ink) = if main {
        (t.bar_ink, t.bar)
    } else {
        (mix(t.bar, t.bar_ink, 0.14), t.bar_ink)
    };
    let (over, down) = (mix(fill, ink, 0.12), mix(fill, ink, 0.2));
    pressable(id, label, t.bar, t.bar_ink)
        .flex_shrink_0()
        .h(px(34.))
        .px(px(14.))
        .flex()
        .items_center()
        .rounded(px(8.))
        .text_size(px(15.))
        .font_weight(SEMIBOLD)
        .bg(fill)
        .text_color(ink)
        .hover(move |s| s.bg(over))
        .active(move |s| s.bg(down))
}

/// A click that opens a settings section.
pub fn open_section(
    section: &'static str,
    cx: &Context<Dashboard>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |this: &mut Dashboard, _, _, cx| {
        this.store
            .update(cx, |store, cx| store.open_section(section, cx));
    })
}

impl Render for Dashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = tokens(cx);
        let radii = window_corner_radii(window, cx);
        let page = self.store.read(cx).page;
        let body = match page {
            Page::Dictations => self.dictations_page(window, cx),
            Page::Words => self.words_page(window, cx),
            Page::Commands => self.commands_page(window, cx),
            Page::Settings => self.settings_page(window, cx),
        };
        div()
            .id("falco")
            .key_context("Falco")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .bg(t.ground)
            .rounded_tl(radii.top_left)
            .rounded_tr(radii.top_right)
            .rounded_bl(radii.bottom_left)
            .rounded_br(radii.bottom_right)
            .text_color(t.ink)
            .text_size(px(16.))
            .line_height(relative(1.45))
            .on_action(cx.listener(|this, _: &ShowDictations, _, cx| {
                this.show(Page::Dictations, cx);
            }))
            .on_action(cx.listener(|this, _: &ShowWords, _, cx| this.show(Page::Words, cx)))
            .on_action(cx.listener(|this, _: &ShowCommands, _, cx| this.show(Page::Commands, cx)))
            .on_action(cx.listener(|this, _: &ShowSettings, _, cx| this.show(Page::Settings, cx)))
            .on_action(cx.listener(|this, _: &Find, window, cx| {
                this.search.update(cx, |input, cx| input.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &Save, _, cx| {
                this.store.update(cx, |store, cx| store.save(cx));
            }))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.back(window, cx)))
            .child(self.voice_panel(window, cx))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .children(self.title_strip(window, cx))
                    .child(self.header(window, cx))
                    .child(div().flex_1().min_h_0().child(body))
                    .children(self.bar(cx)),
            )
    }
}
