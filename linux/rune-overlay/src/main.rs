use rune::tok::type_;
use rune::{
    Align, App, AppSpec, Color, Cx, Cycle, El, OverlayOptions, OverlaySpec, ScreenEdge, col, el,
    row, text,
};
use std::io::{self, BufRead, Write};

const HUD_SIZE: (f32, f32) = (408.0, 118.0);

/// How many recent levels the meter shows: about 0.7 s at 20 a second.
const BARS: usize = 13;
/// "Finishing…": a glow passing over the resting dots, left to right.
const SWEEP: &[(f32, f32)] = &[(0.0, 0.45), (0.2, 1.0), (0.5, 0.45), (1.0, 0.45)];

#[derive(Clone, Default)]
struct Hud {
    /// Recent microphone levels, the newest last.
    levels: [f32; BARS],
    processing: bool,
    command: bool,
    draft: String,
}
impl Hud {
    fn hear(&mut self, level: f32) {
        self.levels.rotate_left(1);
        self.levels[BARS - 1] = level.clamp(0.0, 1.0);
    }
}
/// Linear light, as Rune takes it, not the sRGB values of a colour picker.
fn c(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1.0 }
}
fn surface() -> Color {
    c(0.010, 0.016, 0.019)
}
fn edge() -> Color {
    c(0.045, 0.062, 0.068)
}
fn ink() -> Color {
    c(0.88, 0.92, 0.91)
}
fn view(s: &Hud, _: &mut Cx<Hud>) -> El {
    let accent = if s.processing {
        c(0.50, 0.66, 0.84)
    } else if s.command {
        c(0.91, 0.55, 0.20)
    } else {
        c(0.30, 0.80, 0.62)
    };
    let mut meter = row().key("meter").gap(2.0).center().h(24.0);
    for (i, level) in s.levels.iter().enumerate() {
        let mut bar = el().key(format!("bar-{i}")).radius(1.5).fill(accent);
        bar = if s.processing {
            bar.size(3.0, 3.0).cycle(Cycle {
                period: 1.4,
                phase: i as f32 / BARS as f32 * 0.6,
                stops: SWEEP,
                still: 0.7,
                fps: 30.0,
            })
        } else {
            // Older sound fades out towards the left.
            bar.size(3.0, 3.0 + level * 19.0)
                .opacity(0.35 + 0.65 * (i + 1) as f32 / BARS as f32)
        };
        meter = meter.child(bar);
    }
    let label = if s.processing {
        "Finishing…"
    } else if s.command {
        "Command"
    } else {
        "Listening"
    };
    let mut overlay = col()
        .key("overlay")
        .w_full()
        .h_full()
        .items_center()
        .justify_end()
        .pb(10.0)
        .gap(8.0);
    if !s.draft.is_empty() {
        overlay = overlay.child(
            row()
                .key("draft-card")
                .max_w(390.0)
                .px(14.0)
                .py(8.0)
                .center_y()
                .radius(12.0)
                .fill(surface())
                .border(1.0, edge())
                .child(
                    text(s.draft.clone())
                        .key("draft")
                        .font(type_::BODY)
                        .color(ink())
                        .wrap()
                        .max_lines(2),
                ),
        );
    }
    overlay.child(
        row()
            .key("pill")
            .h(38.0)
            .pl(16.0)
            .pr(13.0)
            .gap(12.0)
            .center()
            .radius(19.0)
            .fill(surface())
            .border(1.0, edge())
            .shadow(
                4.0,
                16.0,
                Color {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.35,
                },
            )
            .child(meter)
            .child(
                // As wide as the longest label, so the pill never changes size.
                row()
                    .min_w(63.0)
                    .child(text(label).key("status").font(type_::LABEL).color(ink())),
            ),
    )
}
/// A spoken phrase, for the rendered scenes.
const SPEECH: [f32; BARS] = [
    0.1, 0.35, 0.7, 0.5, 0.2, 0.05, 0.3, 0.8, 1.0, 0.6, 0.4, 0.75, 0.5,
];
fn spec() -> AppSpec<Hud> {
    AppSpec {
        scenes: &[
            ("listening", |s| {
                s.levels = SPEECH;
            }),
            ("command", |s| {
                s.levels = SPEECH;
                s.command = true;
            }),
            ("processing", |s| {
                s.processing = true;
            }),
            ("draft", |s| {
                s.levels = SPEECH;
                s.draft = "Let's move the design review to Friday morning.".into();
            }),
        ],
        ..AppSpec::new("Falco overlay", HUD_SIZE, Hud::default, view)
    }
}
fn main() {
    if std::env::args().any(|a| a == "--version") {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if std::env::args().any(|a| matches!(a.as_str(), "--snap" | "--tree" | "--list-scenes")) {
        rune::run(spec());
        return;
    }
    let mut app = App::new(spec()).windowless().accessory();
    let overlay = app.overlay(
        OverlaySpec {
            name: "phonon-dictation",
            size: HUD_SIZE,
            edge: ScreenEdge::Bottom,
            margin: 32.0,
            align: Align::Center,
            inset: 0.0,
            interactive: false,
            view,
        }
        .options(OverlayOptions {
            prewarm: true,
            ..Default::default()
        }),
        Hud::default(),
    );
    let control = app.handle();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if let Some(json) = line.strip_prefix("preview ") {
                if let Ok(draft) = serde_json::from_str::<String>(json) {
                    overlay.update(move |s, _| s.draft = draft);
                }
                continue;
            }
            let mut words = line.split_whitespace();
            match words.next() {
                Some("show") => {
                    overlay.update(|s, _| *s = Hud::default());
                    overlay.show();
                }
                Some("hide") => {
                    overlay.hide();
                    overlay.update(|s, _| s.draft.clear());
                }
                Some("command") => overlay.update(|s, _| {
                    s.command = true;
                    s.processing = false;
                    s.draft.clear();
                }),
                Some("processing") => overlay.update(|s, _| {
                    s.processing = true;
                    s.command = false;
                    s.draft.clear();
                }),
                Some("level") => {
                    if let Some(Ok(level)) = words.next().map(str::parse::<f32>) {
                        if level.is_finite() {
                            overlay.update(move |s, _| s.hear(level));
                        }
                    }
                }
                Some("status") => {
                    let request = words.next().unwrap_or("0");
                    let _ = writeln!(io::stdout(), "{:?} {}", overlay.availability(), request);
                    let _ = io::stdout().flush();
                }
                Some("quit") => break,
                _ => {}
            }
        }
        control.quit();
    });
    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_level_is_last_and_old_ones_leave() {
        let mut hud = Hud::default();
        hud.hear(2.0);
        assert_eq!(hud.levels[BARS - 1], 1.0);
        hud.hear(0.5);
        assert_eq!(hud.levels[BARS - 2..], [1.0, 0.5]);
        for _ in 0..BARS {
            hud.hear(0.0);
        }
        assert_eq!(hud.levels, [0.0; BARS]);
    }
}
