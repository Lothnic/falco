//! Usage: three periods side by side, and two weeks of daily words.
use crate::model::{Day, Period, plural, thousands};
use crate::store::Confirm;
use crate::theme::{Tokens, tokens};
use crate::ui::{SEMIBOLD, empty, heading, hint, rule, small};
use crate::window::Dashboard;
use gpui::{AnyElement, Context, Div, FontWeight, Role, Window, div, prelude::*, px, relative};
use gpui_component::tooltip::Tooltip;
use serde_json::json;

const PLOT: f32 = 132.;

/// Which bars carry their number: the latest day, and the highest.
fn labelled(days: &[Day]) -> (usize, usize) {
    let last = days.len().saturating_sub(1);
    let top = (0..days.len()).max_by_key(|i| days[*i].words).unwrap_or(0);
    (last, top)
}

fn chart(days: &[Day], t: &Tokens) -> Div {
    let most = days.iter().map(|d| d.words).max().unwrap_or(0).max(1);
    let (last, top) = labelled(days);
    let summary = days
        .iter()
        .filter(|d| d.words > 0)
        .map(|d| format!("{}: {}", d.date, plural(d.words as usize, "word", "words")))
        .collect::<Vec<_>>()
        .join(", ");
    div().child(
        div()
            .id("daily-words")
            .role(Role::Figure)
            .aria_label(format!("Words a day. {summary}"))
            .flex()
            .gap(px(6.))
            .children(days.iter().enumerate().map(|(index, day)| {
                let height = day.words as f32 / most as f32 * (PLOT - 22.);
                let said = format!(
                    "{} {}: {}",
                    day.day,
                    day.date,
                    plural(day.words as usize, "word", "words")
                );
                // The whole column answers the pointer, not only a short bar.
                div()
                    .id(("day", index))
                    .group("day")
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .h(px(PLOT))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_end()
                            .border_b_1()
                            .border_color(t.edge)
                            .when((index == last || index == top) && day.words > 0, |el| {
                                el.child(
                                    div()
                                        .text_size(px(13.))
                                        .line_height(px(20.))
                                        .child(thousands(day.words)),
                                )
                            })
                            .when(day.words > 0, |el| {
                                el.child(
                                    div()
                                        .w_full()
                                        .max_w(px(28.))
                                        .h(px(height.max(2.)))
                                        .rounded_t(px(height.min(4.)))
                                        .bg(if index == last { t.ink } else { t.edge })
                                        .group_hover("day", |s| s.bg(t.ink)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .pt(px(6.))
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_center()
                            .text_color(if index == last { t.ink } else { t.muted })
                            .child(if index == last {
                                "Today".to_owned()
                            } else {
                                day.day.clone()
                            }),
                    )
                    .tooltip(move |window: &mut Window, cx| {
                        Tooltip::new(said.clone()).build(window, cx)
                    })
            })),
    )
}

impl Dashboard {
    pub(super) fn usage(&self, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let usage = &self.store.read(cx).snapshot.usage;
        if usage.all.dictations == 0 {
            return empty(
                "Nothing counted yet",
                "After your first dictation this shows how much you said and how much typing it saved.",
                t,
            )
            .into_any_element();
        }
        let periods: [(&str, &Period); 3] = [
            ("Today", &usage.today),
            ("Last 7 days", &usage.week),
            ("All time", &usage.all),
        ];
        let cell = |text: String, weight: FontWeight| {
            div()
                .w(relative(0.24))
                .flex_shrink_0()
                .text_right()
                .font_weight(weight)
                .child(text)
        };
        let line = |label: &'static str, values: [String; 3], weight: FontWeight| {
            div()
                .flex()
                .py(px(9.))
                .child(div().flex_1().min_w_0().text_color(t.muted).child(label))
                .children(values.map(|v| cell(v, weight)))
        };
        let of = |read: fn(&Period) -> String| periods.map(|(_, p)| read(p));
        let pace = match (usage.wpm, usage.streak) {
            (0, _) => String::new(),
            (wpm, 0 | 1) => format!("You speak about {wpm} words a minute."),
            (wpm, days) => format!(
                "You speak about {wpm} words a minute and have dictated {days} days in a row."
            ),
        };
        let table = div()
            .child(
                div()
                    .flex()
                    .pb(px(8.))
                    .child(div().flex_1())
                    .children(periods.map(|(name, _)| {
                        cell(name.to_owned(), SEMIBOLD)
                            .text_size(px(14.))
                            .text_color(t.muted)
                    })),
            )
            .child(rule(t))
            .child(line("Words", of(|p| thousands(p.words)), SEMIBOLD))
            .child(rule(t))
            .child(line(
                "Dictations",
                of(|p| thousands(p.dictations)),
                FontWeight(400.),
            ))
            .child(rule(t))
            .child(line(
                "Time speaking",
                of(|p| p.time.clone()),
                FontWeight(400.),
            ))
            .child(rule(t))
            .child(line(
                "Saved over typing",
                of(|p| p.saved.clone()),
                FontWeight(400.),
            ));
        div()
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(
                div()
                    .child(heading("Words a day"))
                    .child(div().h(px(8.)))
                    .child(chart(&usage.daily, t)),
            )
            .child(table)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(hint(pace, t))
                    .child(small("reset-stats", "Reset counts").on_click(cx.listener(
                        |this, _, window, cx| {
                            let ask = Confirm {
                                title: "Reset all usage counts?".into(),
                                detail: "Every count goes back to zero. This can't be undone."
                                    .into(),
                                verb: "Reset counts",
                                danger: true,
                                request: json!({"action": "reset_stats", "confirmed": true}),
                            };
                            this.confirm(ask, window, cx);
                        },
                    ))),
            )
            .into_any_element()
    }
}
