//! What you said lately, newest first, ready to copy again.
use crate::model::{Dictation, matches, now, plural, when};
use crate::store::Confirm;
use crate::theme::tokens;
use crate::ui::{empty, hint, icon_button, paragraphs, pressable, rule, small};
use crate::window::{Dashboard, open_section};
use gpui::{AnyElement, ClickEvent, Context, Role, Window, div, prelude::*, px, relative};
use gpui_component::IconName;
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Textarea;
use gpui_kit_assets::IconName as Lucide;
use serde_json::json;

/// Older dictations shown before "Show all".
const FIRST: usize = 6;

impl Dashboard {
    fn copy(
        text: String,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, _, _, cx| this.act(json!({"action": "copy", "text": text}), cx))
    }

    fn edit(
        text: String,
        cx: &Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static {
        cx.listener(move |this, _, window, cx| this.edit_dictation(text.clone(), window, cx))
    }

    pub(crate) fn dictations_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let store = self.store.read(cx);
        let shot = &store.snapshot;
        if !store.loaded {
            return div().into_any_element();
        }
        let query = store.query();
        let now = now();
        let found: Vec<&Dictation> = shot
            .recent
            .iter()
            .filter(|d| matches(query, &[&d.text]))
            .collect();

        let today = &shot.usage.today;
        let summary = (today.words > 0 && query.is_empty()).then(|| {
            let text = format!(
                "{} today, {} saved over typing",
                plural(today.words as usize, "word", "words"),
                today.saved
            );
            pressable("today", format!("{text}. Open usage"), t.ground, t.ink)
                .rounded(px(4.))
                .text_size(px(15.))
                .text_color(t.muted)
                .hover(|s| s.text_color(t.ink).underline())
                .child(text)
                .on_click(open_section("stats", cx))
        });

        let mut page = div().flex().flex_col();
        if found.is_empty() {
            let (title, detail) = if !query.is_empty() {
                (
                    format!("Nothing you said matches “{query}”"),
                    "Only dictations since you signed in are searched.".to_owned(),
                )
            } else if shot.hotkey.is_empty() && shot.toggle_hotkey.is_empty() {
                (
                    "Choose a key first".to_owned(),
                    "Pick the key you want to hold while speaking, in Settings under General."
                        .to_owned(),
                )
            } else {
                let how = match shot.hotkey.as_str() {
                    "" => format!(
                        "Press {}, say something, and press it again.",
                        shot.toggle_hotkey
                    ),
                    key => format!("Hold {key}, say something, and let go."),
                };
                (
                    "Say something".to_owned(),
                    format!(
                        "Click into any text field. {how} The words appear there, and a copy \
                         is kept here until you sign out."
                    ),
                )
            };
            page = page.child(empty(title, detail, t)).children(summary);
            return self.scroller("dictations", page, window);
        }

        let mut editing = store.dictation.as_ref().map(|(old, _)| old.as_str());
        let limit = if store.show_all || !query.is_empty() {
            found.len()
        } else {
            1 + FIRST
        };
        let more = found.len().saturating_sub(limit);
        let latest_first = query.is_empty();
        let mut rows: Vec<AnyElement> = Vec::new();
        for (index, entry) in found.iter().take(limit).enumerate() {
            let time = entry.at.map(|at| when(at, now)).unwrap_or_default();
            if editing == Some(entry.text.as_str()) {
                // The same words said twice are edited in one place only.
                editing = None;
                rows.push(self.dictation_editor(index, cx));
            } else if index == 0 && latest_first {
                let long = entry.text.chars().count() > 260;
                rows.push(
                    div()
                        .pt(px(8.))
                        .pb(px(28.))
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(
                            paragraphs(&entry.text)
                                .text_size(px(if long { 18. } else { 24. }))
                                .line_height(relative(if long { 1.5 } else { 1.4 })),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    Button::new("copy-latest")
                                        .label("Copy")
                                        .icon(IconName::Copy)
                                        .primary()
                                        .on_click(Self::copy(entry.text.clone(), cx)),
                                )
                                .child(
                                    Button::new("edit-latest")
                                        .label("Edit")
                                        .outline()
                                        .on_click(Self::edit(entry.text.clone(), cx)),
                                )
                                .child(div().flex_1())
                                .child(hint(time, t)),
                        )
                        .into_any_element(),
                );
            } else {
                rows.push(
                    div()
                        .id(("dictation", index))
                        .role(Role::ListItem)
                        .child(rule(t))
                        .child(
                            div()
                                .py(px(13.))
                                .flex()
                                .items_start()
                                .gap(px(16.))
                                .child(
                                    hint(time, t)
                                        .w(px(52.))
                                        .flex_shrink_0()
                                        .line_height(px(24.)),
                                )
                                .child(paragraphs(&entry.text).flex_1().min_w_0())
                                .child(
                                    div()
                                        .flex()
                                        .flex_shrink_0()
                                        .mt(px(-4.))
                                        .child(
                                            icon_button(("copy", index), IconName::Copy, "Copy")
                                                .on_click(Self::copy(entry.text.clone(), cx)),
                                        )
                                        .child(
                                            icon_button(
                                                ("edit", index),
                                                Lucide::Pencil,
                                                "Edit a copy",
                                            )
                                            .on_click(Self::edit(entry.text.clone(), cx)),
                                        ),
                                ),
                        )
                        .into_any_element(),
                );
            }
        }
        page = page
            .children(rows)
            .when(more > 0, |el| {
                el.child(rule(t)).child(div().pt(px(14.)).flex().child(
                    small("show-all", format!("Show {more} more")).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.store.update(cx, |store, cx| {
                                store.show_all = true;
                                cx.notify();
                            });
                        },
                    )),
                ))
            })
            .child(
                div()
                    .mt(px(24.))
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(t.line)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(2.))
                            .children(summary)
                            .child(hint("Kept in memory only, until you sign out.", t)),
                    )
                    .child(small("clear-history", "Clear all").on_click(cx.listener(
                        |this, _, window, cx| {
                            let ask = Confirm {
                                title: "Clear all dictations?".into(),
                                detail: "Text already typed into your apps stays where it is. \
                                         Usage counts stay too."
                                    .into(),
                                verb: "Clear all",
                                danger: true,
                                request: json!({"action": "clear_history", "confirmed": true}),
                            };
                            this.confirm(ask, window, cx);
                        },
                    ))),
            );
        self.scroller("dictations", page, window)
    }

    fn dictation_editor(&self, index: usize, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        div()
            .id(("dictation-editor", index))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                Textarea::new(&self.dictation)
                    .aria_label("Edit a copy of this dictation")
                    .text_size(px(17.)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        Button::new("copy-edited")
                            .label("Copy edited text")
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| {
                                let text = this.dictation.read(cx).value().to_string();
                                this.act(json!({"action": "copy", "text": text}), cx);
                            })),
                    )
                    .child(
                        Button::new("close-editor")
                            .label("Close")
                            .outline()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.store.update(cx, |store, cx| {
                                    store.dictation = None;
                                    cx.notify();
                                });
                            })),
                    )
                    .child(hint("The original stays as you said it.", t).ml(px(8.))),
            )
            .into_any_element()
    }
}
