//! Short answers to the questions people have.
use crate::store::Page;
use crate::theme::tokens;
use crate::ui::{heading, small};
use crate::window::Dashboard;
use gpui::{AnyElement, Context, div, prelude::*, px};

impl Dashboard {
    pub(super) fn help(&self, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let shot = &self.store.read(cx).snapshot;
        let key = match (shot.hotkey.as_str(), shot.toggle_hotkey.as_str()) {
            ("", "") => {
                "Choose a dictation key under General, then hold it while you speak.".to_owned()
            }
            ("", toggle) => {
                format!("Click into a text field, press {toggle}, speak, and press it again.")
            }
            (hold, "") => format!("Click into a text field, hold {hold}, speak, and let go."),
            (hold, toggle) => format!(
                "Click into a text field, hold {hold}, speak, and let go. For longer texts press \
                 {toggle} to start and again to finish."
            ),
        };
        // Title, answer, where to go next: a settings section, or a page.
        let topics: Vec<(&'static str, String, &'static str, &'static str)> = vec![
            ("Dictate", key, "general", "Change the keys"),
            (
                "Nothing happens when I press the key",
                "Check that dictation is on, then test the keys. If they aren't heard, set up \
                 typing access under Advanced."
                    .into(),
                "advanced",
                "Open Advanced",
            ),
            (
                "It hears the wrong microphone",
                "Pick the microphone by name instead of the system default, then test it.".into(),
                "audio",
                "Open Audio",
            ),
            (
                "It misspells a name",
                "Add the name to your words. If Falco writes something else instead, add that too."
                    .into(),
                "words",
                "Open Words",
            ),
            (
                "I speak another language",
                "Parakeet knows English and 24 other European languages. For Hindi and the rest, \
                 choose a Whisper model and your language."
                    .into(),
                "speech",
                "Open Speech",
            ),
            (
                "Rewrite something by voice",
                "Turn on Command Mode, select some text, press its shortcut and say what to \
                 change. With nothing selected it drafts new text. It needs Wayland."
                    .into(),
                "general",
                "Open General",
            ),
            (
                "It is slow",
                "Under Speech, let the graphics card do the work, or choose a smaller model. \
                 The refiner adds a moment too; you can turn it off."
                    .into(),
                "speech",
                "Open Speech",
            ),
        ];
        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .children(
                topics
                    .into_iter()
                    .enumerate()
                    .map(|(index, (title, text, target, link))| {
                        div()
                            .max_w(px(600.))
                            .child(heading(title))
                            .child(div().pt(px(4.)).text_color(t.muted).child(text))
                            .child(div().pt(px(10.)).flex().child(
                                small(("help", index), link).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.store.update(cx, |store, cx| match target {
                                            "words" => store.go(Page::Words, cx),
                                            section => store.open_section(section, cx),
                                        });
                                    },
                                )),
                            ))
                    }),
            )
            .into_any_element()
    }
}
