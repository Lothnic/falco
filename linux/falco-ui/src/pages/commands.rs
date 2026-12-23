//! Everything you can say, and what it does.
use crate::model::{VoiceCommand, matches};
use crate::theme::tokens;
use crate::ui::{SEMIBOLD, empty, heading, hint, pressable, rule};
use crate::window::Dashboard;
use gpui::{AnyElement, Context, Role, Window, div, prelude::*, px};

impl Dashboard {
    pub(crate) fn commands_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = tokens(cx);
        let store = self.store.read(cx);
        if !store.loaded {
            return div().into_any_element();
        }
        let (query, all) = (store.query(), &store.snapshot.commands);
        let mut groups: Vec<&str> = Vec::new();
        for command in all {
            if !groups.contains(&command.group.as_str()) {
                groups.push(&command.group);
            }
        }
        let group = store.command_group.as_str();
        let found = |c: &&VoiceCommand| {
            // A search looks everywhere, whichever group was chosen before.
            if query.is_empty() {
                group.is_empty() || c.group == group
            } else {
                matches(
                    query,
                    &[&c.group, &c.section, &c.phrase, &c.detail, &c.note],
                )
            }
        };
        let mut chips = vec![("All", String::new())];
        chips.extend(groups.iter().map(|g| (*g, (*g).to_owned())));
        let chips: Vec<_> = chips
            .into_iter()
            .map(|(label, value)| {
                let on = query.is_empty() && value == group;
                let label = label.to_owned();
                pressable(label.clone(), label.clone(), t.ground, t.ink)
                    .aria_selected(on)
                    .px(px(12.))
                    .py(px(5.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(if on { t.ink } else { t.line })
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .when(on, |el| el.bg(t.ink).text_color(t.ground))
                    .when(!on, |el| el.hover(|s| s.bg(t.hover)))
                    .child(label)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.store.update(cx, |store, cx| {
                            store.command_group = value.clone();
                            store.queries.remove(&store.page.clone());
                            cx.notify();
                        });
                        this.search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                    }))
            })
            .collect();

        let mut sections: Vec<AnyElement> = Vec::new();
        let mut rows: Vec<&VoiceCommand> = all.iter().filter(found).collect();
        let nothing = rows.is_empty();
        while !rows.is_empty() {
            let (group, title) = (rows[0].group.clone(), rows[0].section.clone());
            let end = rows
                .iter()
                .position(|c| c.section != title || c.group != group)
                .unwrap_or(rows.len());
            let rest = rows.split_off(end);
            // A note shared by a whole section is said once, under its heading.
            let shared = rows.len() > 1 && rows.iter().all(|c| c.note == rows[0].note);
            let note = shared
                .then(|| rows[0].note.clone())
                .filter(|n| !n.is_empty());
            sections.push(
                div()
                    .child(heading(title))
                    .children(note.map(|note| hint(note, t)))
                    .child(div().h(px(10.)))
                    .children(rows.iter().enumerate().map(|(index, command)| {
                        div()
                            .id(gpui::SharedString::from(format!(
                                "{}-{index}",
                                command.phrase
                            )))
                            .role(Role::ListItem)
                            .child(rule(t))
                            .child(
                                div()
                                    .py(px(10.))
                                    .flex()
                                    .items_start()
                                    .gap(px(20.))
                                    .child(
                                        div()
                                            .w(px(280.))
                                            .flex_shrink_0()
                                            .font_weight(SEMIBOLD)
                                            .child(command.phrase.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(command.detail.clone())
                                            .when(!shared && !command.note.is_empty(), |el| {
                                                el.child(hint(command.note.clone(), t))
                                            }),
                                    ),
                            )
                    }))
                    .into_any_element(),
            );
            rows = rest;
        }
        let page = div()
            .pt(px(4.))
            .flex()
            .flex_col()
            .gap(px(36.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .child(hint(
                        "Say these while you dictate. They are in English whichever language you speak.",
                        t,
                    ).text_size(px(15.)))
                    .child(div().flex().flex_wrap().gap(px(8.)).children(chips)),
            )
            .when(nothing, |el| {
                el.child(empty(
                    format!("No command matches “{query}”"),
                    "Try one word, such as “line” or “volume”.",
                    t,
                ))
            })
            .children(sections);
        self.scroller("commands", page, window)
    }
}
