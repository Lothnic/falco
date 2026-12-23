//! Draw every screen without a desktop, through the renderer the window uses.
//!
//! Each screen must draw without a panic. With FALCO_SCREENS set to a folder,
//! and a graphics adapter, each is also saved there as a PNG to look at.
use falco_ui::assets::Assets;
use falco_ui::bridge::Update;
use falco_ui::model::{Snapshot, now};
use falco_ui::store::{Editor, Page, Store};
use falco_ui::{app, window};
use gpui::{AppContext as _, Context, HeadlessAppContext, px, size};
use gpui_component::{ActiveTheme as _, ThemeMode};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

type Setup = fn(&mut Store, &mut Context<Store>);

fn screens() -> Vec<(&'static str, Setup)> {
    vec![
        ("dictations", |_, _| {}),
        ("listening", |s, _| s.snapshot.recording = true),
        ("empty", |s, _| {
            s.snapshot.recent.clear();
            s.snapshot.usage = Default::default();
        }),
        ("missing", |s, cx| {
            let reason = "Falco isn't running. Open it from your apps.".to_owned();
            s.update(Update::Unreachable(reason), cx);
        }),
        ("off", |s, _| s.snapshot.running = false),
        ("editing", |s, _| {
            let text = s.snapshot.recent[1].text.clone();
            s.dictation = Some((text.clone(), text));
        }),
        ("words", |s, cx| s.go(Page::Words, cx)),
        ("word-editor", |s, cx| {
            s.go(Page::Words, cx);
            s.word = Some(Editor {
                old: Some("Falco".into()),
                first: "Falco".into(),
                second: "falcon, fall co".into(),
                saving: false,
            });
            s.say("“falcon” already belongs to another word.", true, cx);
        }),
        ("commands", |s, cx| s.go(Page::Commands, cx)),
        ("general", |s, cx| {
            s.open_section("general", cx);
            s.edit("command_mode", "true".into(), cx);
        }),
        ("audio", |s, cx| s.open_section("audio", cx)),
        ("saving", |s, cx| {
            s.open_section("speech", cx);
            s.snapshot.job.busy = true;
            s.snapshot.job.cancellable = true;
            s.snapshot.job.progress = 42;
            s.snapshot.job.message = "Downloading Whisper small…".into();
        }),
        ("search", |s, cx| {
            s.go(Page::Settings, cx);
            s.queries.insert(Page::Settings, "silence".into());
        }),
        ("usage", |s, cx| s.open_section("stats", cx)),
        ("updates", |s, cx| s.open_section("updates", cx)),
        ("help", |s, cx| s.open_section("help", cx)),
        ("offer", |s, _| s.snapshot.refiner_offer = true),
    ]
}

fn draw(mode: ThemeMode, tag: &str, width: f32, height: f32) {
    let folder = std::env::var_os("FALCO_SCREENS").map(PathBuf::from);
    let only = std::env::var("FALCO_ONLY").unwrap_or_default();
    let saving = folder.is_some();
    let text = Arc::new(gpui_renderer_wgpu::CosmicTextSystem::new("DejaVu Sans"));
    let mut cx = HeadlessAppContext::with_platform(text, Arc::new(Assets), move || {
        if saving {
            gpui_platform::current_headless_renderer()
        } else {
            Ok(None)
        }
    });
    cx.update(app::prepare);
    for (name, setup) in screens() {
        if !only.is_empty() && !only.split(',').any(|o| o == name) {
            continue;
        }
        let mut snapshot: Snapshot =
            serde_json::from_str(include_str!("../fixtures/snapshot.json")).unwrap();
        let theme = snapshot
            .settings
            .iter_mut()
            .find(|f| f.key == "window_theme");
        theme.unwrap().value = tag.into();
        let age = now() - snapshot.recent[0].at.unwrap() - 120;
        for entry in &mut snapshot.recent {
            entry.at = entry.at.map(|at| at + age);
        }
        let store = cx.update(|cx| {
            cx.new(|cx| {
                let mut store = Store::new(None);
                store.update(Update::Snapshot(Box::new(snapshot)), cx);
                setup(&mut store, cx);
                store
            })
        });
        let handle = cx
            .open_window(size(px(width), px(height)), |window, cx| {
                window::root(store, window, cx)
            })
            .unwrap();
        for _ in 0..4 {
            cx.run_until_parked();
            cx.advance_clock(Duration::from_millis(400));
            cx.update_window(handle.into(), |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            })
            .unwrap();
        }
        cx.update(|cx| assert_eq!(cx.theme().is_dark(), mode.is_dark(), "{name}"));
        if let Some(folder) = &folder {
            let image = cx.capture_screenshot(handle.into()).unwrap();
            image
                .save(folder.join(format!("{name}-{width}-{tag}.png")))
                .unwrap();
        }
        cx.update_window(handle.into(), |_, window, _| window.remove_window())
            .unwrap();
    }
}

#[test]
fn light() {
    draw(ThemeMode::Light, "light", 1100., 780.);
}

#[test]
fn dark() {
    draw(ThemeMode::Dark, "dark", 1100., 780.);
}

#[test]
fn light_at_the_smallest_size() {
    draw(ThemeMode::Light, "light", 860., 600.);
}

#[test]
fn dark_at_the_smallest_size() {
    draw(ThemeMode::Dark, "dark", 860., 600.);
}
