//! The spellings, shorthand and names Falco knows.
use crate::model::matches;
use crate::store::Confirm;
use crate::theme::{Tokens, tokens};
use crate::ui::{SEMIBOLD, empty, heading, hint, icon_button, rule, small};
use crate::window::Dashboard;
use gpui::{AnyElement, Context, Div, IntoElement, Role, Window, div, prelude::*, px};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, Textarea};
use gpui_component::{Disableable as _, IconName};
use gpui_kit_assets::IconName as Lucide;
use serde_json::json;

fn section(title: &'static str, detail: &'static str, add: impl IntoElement, t: &Tokens) -> Div {
    div()
        .flex()
        .items_end()
        .justify_between()
        .gap(px(24.))
        .pb(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(heading(title))
                .child(hint(detail, t)),
        )
        .child(add)
}

fn labelled(label: &'static str, input: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(SEMIBOLD)
                .child(label),
        )
        .child(input)
}

fn row(
    id: (&'static str, usize),
    t: &Tokens,
    left: String,
    right: String,
    actions: Div,
) -> AnyElement {
    div()
        .id(id)
        .role(Role::ListItem)
        .child(rule(t))
        .child(
            div()
                .py(px(10.))
                .flex()
                .items_start()
                .gap(px(16.))
                .child(
                    div()
                        .w(px(200.))
                        .flex_shrink_0()
                        .font_weight(SEMIBOLD)
                        .child(left),
                )
                .child(div().flex_1().min_w_0().text_color(t.muted).child(right))
                .child(actions.flex().flex_shrink_0().my(px(-4.))),
        )
        .into_any_element()
}

impl Dashboard {
    pub(crate) fn words_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let store = self.store.read(cx);
        let (query, shot) = (store.query(), &store.snapshot);
        if !store.loaded {
            return div().into_any_element();
        }
        let editing_word = store.word.clone();
        let editing_snippet = store.snippet.clone();
        let old_word = editing_word.as_ref().and_then(|w| w.old.clone());
        let old_snippet = editing_snippet.as_ref().and_then(|s| s.old.clone());

        let mut words = Vec::new();
        for (index, word) in shot.words.iter().enumerate() {
            if old_word.as_ref() == Some(&word.word) {
                words.push(self.word_editor(cx));
                continue;
            }
            if !matches(query, &[&word.word, &word.phrases.join(" ")]) {
                continue;
            }
            let (entry, name) = (word.clone(), word.word.clone());
            let heard = match word.phrases.is_empty() {
                true => "Heard as it is spelled".to_owned(),
                false => format!("Also heard as {}", word.phrases.join(", ")),
            };
            let actions = div()
                .child(
                    icon_button(("edit-word", index), Lucide::Pencil, "Edit").on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.edit_word(Some(entry.clone()), window, cx);
                        }),
                    ),
                )
                .child(
                    icon_button(("remove-word", index), Lucide::Trash, "Remove").on_click(
                        cx.listener(move |this, _, window, cx| {
                            let ask = Confirm {
                                title: format!("Remove “{name}”?"),
                                detail: "Falco will go back to guessing its spelling.".into(),
                                verb: "Remove",
                                danger: true,
                                request: json!({"action": "remove_word", "word": name}),
                            };
                            this.confirm(ask, window, cx);
                        }),
                    ),
                );
            words.push(row(("word", index), t, word.word.clone(), heard, actions));
        }

        let mut snippets = Vec::new();
        for (index, snippet) in shot.snippets.iter().enumerate() {
            if old_snippet.as_ref() == Some(&snippet.phrase) {
                snippets.push(self.snippet_editor(cx));
                continue;
            }
            if !matches(query, &[&snippet.phrase, &snippet.text]) {
                continue;
            }
            let (entry, phrase) = (snippet.clone(), snippet.phrase.clone());
            let actions = div()
                .child(
                    icon_button(("edit-snippet", index), Lucide::Pencil, "Edit").on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.edit_snippet(Some(entry.clone()), window, cx);
                        }),
                    ),
                )
                .child(
                    icon_button(("remove-snippet", index), Lucide::Trash, "Remove").on_click(
                        cx.listener(move |this, _, window, cx| {
                            let ask = Confirm {
                                title: format!("Remove the snippet “{phrase}”?"),
                                detail: "Saying it will type those words again.".into(),
                                verb: "Remove",
                                danger: true,
                                request: json!({"action": "remove_snippet", "phrase": phrase}),
                            };
                            this.confirm(ask, window, cx);
                        }),
                    ),
                );
            let text = snippet.text.clone();
            snippets.push(row(
                ("snippet", index),
                t,
                snippet.phrase.clone(),
                text,
                actions,
            ));
        }

        let learned: Vec<_> = shot
            .learned_words
            .iter()
            .filter(|w| matches(query, &[w]))
            .cloned()
            .collect();
        let new_word = editing_word.as_ref().is_some_and(|w| w.old.is_none());
        let new_snippet = editing_snippet.as_ref().is_some_and(|s| s.old.is_none());
        let searching = !query.is_empty();
        if searching
            && words.is_empty()
            && snippets.is_empty()
            && learned.is_empty()
            && !new_word
            && !new_snippet
        {
            let title = format!("No word or snippet matches “{query}”");
            let page = empty(title, "Clear the search to see them all.", t);
            return self.scroller("words", page, window);
        }

        let quiet = |text: &'static str| {
            div()
                .child(rule(t))
                .child(hint(text, t).py(px(14.)))
                .into_any_element()
        };
        if words.is_empty() && !searching && !new_word {
            words.push(quiet(
                "No words yet. Add names, products and jargon Falco gets wrong.",
            ));
        }
        if snippets.is_empty() && !searching && !new_snippet {
            snippets.push(quiet(
                "No snippets yet. Say “my address” and have the whole address typed.",
            ));
        }
        let page = div()
            .flex()
            .flex_col()
            .gap(px(44.))
            .pt(px(8.))
            .when(!words.is_empty() || new_word, |page| {
                page.child(
                    div()
                        .child(section(
                            "Words",
                            "Always spelled your way.",
                            Button::new("add-word")
                                .label("Add word")
                                .icon(IconName::Plus)
                                .outline()
                                .disabled(new_word)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.edit_word(None, window, cx);
                                })),
                            t,
                        ))
                        .when(new_word, |el| el.child(self.word_editor(cx)))
                        .children(words),
                )
            })
            .when(!snippets.is_empty() || new_snippet, |page| {
                page.child(
                    div()
                        .child(section(
                            "Snippets",
                            "Say a short phrase to type a longer text.",
                            Button::new("add-snippet")
                                .label("Add snippet")
                                .icon(IconName::Plus)
                                .outline()
                                .disabled(new_snippet)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.edit_snippet(None, window, cx);
                                })),
                            t,
                        ))
                        .when(new_snippet, |el| el.child(self.snippet_editor(cx)))
                        .children(snippets),
                )
            })
            .when(!learned.is_empty(), |page| {
                page.child(
                    div()
                        .child(section(
                            "Learned names",
                            "Picked up from what the refiner keeps correcting.",
                            small("clear-learned", "Forget all")
                                .on_click(cx.listener(|this, _, window, cx| {
                                let ask = Confirm {
                                    title: "Forget all learned names?".into(),
                                    detail: "Words you added yourself are kept.".into(),
                                    verb: "Forget all",
                                    danger: true,
                                    request: json!({"action": "clear_learned", "confirmed": true}),
                                };
                                this.confirm(ask, window, cx);
                            })),
                            t,
                        ))
                        .child(rule(t))
                        .child(div().py(px(12.)).child(learned.join(", "))),
                )
            });
        self.scroller("words", page, window)
    }

    fn editor_actions(
        &self,
        saving: bool,
        save: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        close: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .flex()
            .gap(px(8.))
            .child(
                Button::new("save-entry")
                    .label("Save")
                    .primary()
                    .loading(saving)
                    .disabled(saving)
                    .on_click(cx.listener(move |this, _, _, cx| save(this, cx))),
            )
            .child(
                Button::new("close-entry")
                    .label("Cancel")
                    .outline()
                    .disabled(saving)
                    .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
            )
    }

    fn word_editor(&self, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let saving = self.store.read(cx).word.as_ref().is_some_and(|w| w.saving);
        div()
            .id("word-editor")
            .child(rule(t))
            .child(
                div()
                    .py(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .gap(px(16.))
                            .child(labelled(
                                "Spelling",
                                Input::new(&self.first).aria_label("Spelling"),
                            ))
                            .child(labelled(
                                "Also heard as",
                                Input::new(&self.second).aria_label("Also heard as"),
                            )),
                    )
                    .child(hint(
                        "Write what Falco types instead of this word, with commas between. \
                         Leave it empty if you don't know yet.",
                        t,
                    ))
                    .child(self.editor_actions(
                        saving,
                        |this, cx| this.save_word(cx),
                        |this, cx| {
                            this.store.update(cx, |store, cx| {
                                store.word = None;
                                cx.notify();
                            });
                        },
                        cx,
                    )),
            )
            .into_any_element()
    }

    fn snippet_editor(&self, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let saving = self
            .store
            .read(cx)
            .snippet
            .as_ref()
            .is_some_and(|s| s.saving);
        div()
            .id("snippet-editor")
            .child(rule(t))
            .child(
                div()
                    .py(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(labelled(
                        "When I say",
                        Input::new(&self.snippet_phrase).aria_label("When I say"),
                    ))
                    .child(labelled(
                        "Type this",
                        Textarea::new(&self.snippet_text).aria_label("Type this"),
                    ))
                    .child(self.editor_actions(
                        saving,
                        |this, cx| this.save_snippet(cx),
                        |this, cx| {
                            this.store.update(cx, |store, cx| {
                                store.snippet = None;
                                cx.notify();
                            });
                        },
                        cx,
                    )),
            )
            .into_any_element()
    }
}
