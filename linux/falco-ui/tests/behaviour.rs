//! What the window promises whoever uses it, checked without a desktop.
use falco_ui::bridge::Update;
use falco_ui::instance::Route;
use falco_ui::model::{Snapshot, Status};
use falco_ui::store::{Page, Store};
use falco_ui::{app, window};
use gpui::{
    AnyWindowHandle, AppContext as _, Entity, KeyDownEvent, KeyUpEvent, Keystroke, PlatformInput,
    TestAppContext,
};
use gpui_component::{ActiveTheme as _, WindowExt as _};
use serde_json::{Value, json};

fn snapshot() -> Snapshot {
    serde_json::from_str(include_str!("../fixtures/snapshot.json")).unwrap()
}

fn store(cx: &mut TestAppContext) -> Entity<Store> {
    cx.update(|cx| {
        cx.new(|cx| {
            let mut store = Store::new(None);
            store.update(Update::Snapshot(Box::new(snapshot())), cx);
            store
        })
    })
}

fn poll(store: &Entity<Store>, cx: &mut TestAppContext, change: impl FnOnce(&mut Snapshot)) {
    let mut next = snapshot();
    change(&mut next);
    store.update(cx, |s, cx| s.update(Update::Snapshot(Box::new(next)), cx));
}

fn reply(store: &Entity<Store>, cx: &mut TestAppContext, result: Result<Value, String>) {
    let request = store.read_with(cx, |s, _| s.sent.last().unwrap().clone());
    store.update(cx, |s, cx| s.update(Update::Reply { request, result }, cx));
}

async fn open(store: &Entity<Store>, cx: &mut TestAppContext) -> AnyWindowHandle {
    cx.update(app::prepare);
    let opening = cx.update(|cx| window::open(store.clone(), cx));
    let handle = opening.await.unwrap();
    cx.run_until_parked();
    handle.into()
}

#[gpui::test]
fn edits_survive_polling_and_clear_when_their_own_job_ends(cx: &mut TestAppContext) {
    let store = store(cx);
    store.update(cx, |s, cx| {
        s.edit("auto_space", "false".into(), cx);
        s.save(cx);
        assert_eq!(s.sent[0]["changes"], json!({"auto_space": false}));
        // Typed while the first save runs: not part of it.
        s.edit("typing_wpm", "55".into(), cx);
    });
    reply(&store, cx, Ok(json!({"ok": true, "job_id": "a"})));
    poll(&store, cx, |s| (s.job.id, s.job.busy) = ("a".into(), true));
    store.read_with(cx, |s, _| assert_eq!(s.edits.len(), 2));
    poll(&store, cx, |s| s.job.id = "someone-else".into());
    store.read_with(cx, |s, _| assert_eq!(s.edits.len(), 2));
    poll(&store, cx, |s| s.job.id = "a".into());
    store.read_with(cx, |s, _| {
        assert_eq!(s.edits.keys().collect::<Vec<_>>(), ["typing_wpm"]);
        assert!(s.saving.is_none());
    });
}

#[gpui::test]
fn a_failed_cancelled_or_refused_save_keeps_every_edit(cx: &mut TestAppContext) {
    for ending in ["failed", "cancelled", "refused", "unreachable"] {
        let store = store(cx);
        store.update(cx, |s, cx| {
            s.edit("auto_space", "false".into(), cx);
            s.save(cx);
        });
        match ending {
            "refused" => reply(
                &store,
                cx,
                Ok(json!({"ok": false, "error": "Choose another key."})),
            ),
            "unreachable" => reply(&store, cx, Err("Falco stopped answering.".into())),
            _ => {
                reply(&store, cx, Ok(json!({"ok": true, "job_id": "a"})));
                poll(&store, cx, |s| {
                    s.job.id = "a".into();
                    s.job.failed = ending == "failed";
                    s.job.cancelled = ending == "cancelled";
                    s.job.message = "No connection.".into();
                });
            }
        }
        store.read_with(cx, |s, _| {
            assert_eq!(s.value("auto_space"), "false", "{ending}");
            assert!(s.saving.is_none(), "{ending}: it can be saved again");
            assert!(s.notice.is_some(), "{ending}: the reason is shown");
        });
    }
}

#[gpui::test]
fn a_value_put_back_is_not_an_edit_and_nonsense_is_not_sent(cx: &mut TestAppContext) {
    let store = store(cx);
    store.update(cx, |s, cx| {
        let saved = s.value("typing_wpm").to_owned();
        s.edit("typing_wpm", "fast".into(), cx);
        s.save(cx);
        assert!(s.sent.is_empty() && s.notice.as_ref().unwrap().error);
        s.edit("typing_wpm", saved, cx);
        assert!(s.edits.is_empty() && !s.has_drafts());
    });
}

#[gpui::test]
fn an_unreachable_service_is_never_shown_as_running(cx: &mut TestAppContext) {
    let store = store(cx);
    poll(&store, cx, |s| s.recording = true);
    store.read_with(cx, |s, _| assert_eq!(s.status(), Status::Listening));
    store.update(cx, |s, cx| {
        s.edit("auto_space", "false".into(), cx);
        s.update(Update::Unreachable("Falco isn't running.".into()), cx);
        assert_eq!(s.status(), Status::Missing);
        assert_eq!(s.edits.len(), 1);
    });
    cx.update(|cx| {
        cx.new(|_| {
            let store = Store::new(None);
            assert_eq!(store.status(), Status::Connecting);
            store
        })
    });
}

#[gpui::test]
fn settings_show_only_when_what_they_depend_on_is_on(cx: &mut TestAppContext) {
    let store = store(cx);
    store.update(cx, |s, cx| {
        let field = |s: &Store, key: &str| s.snapshot.field(key).unwrap().clone();
        let shortcut = field(s, "command_hotkey");
        assert!(!s.applies(&shortcut));
        s.edit("command_mode", "true".into(), cx);
        assert!(s.applies(&shortcut), "an unsaved switch counts");
        let languages = field(s, "auto_languages");
        assert!(s.applies(&languages));
        s.edit("language", "hi".into(), cx);
        assert!(!s.applies(&languages));
    });
}

#[gpui::test]
fn the_offer_waits_for_a_quiet_moment_and_is_answered_once(cx: &mut TestAppContext) {
    let store = store(cx);
    let offers = |cx: &mut TestAppContext| store.read_with(cx, |s, _| s.offers_acceleration());
    poll(&store, cx, |s| {
        (s.refiner_offer, s.recording) = (true, true)
    });
    assert!(!offers(cx));
    poll(&store, cx, |s| (s.refiner_offer, s.job.busy) = (true, true));
    assert!(!offers(cx));
    poll(&store, cx, |s| s.refiner_offer = true);
    assert!(offers(cx));
    store.update(cx, |s, cx| s.edit("auto_space", "false".into(), cx));
    assert!(!offers(cx));
    store.update(cx, |s, cx| {
        s.discard(cx);
        s.answer_offer(true, cx);
        s.answer_offer(false, cx);
        assert_eq!(s.sent, [json!({"action": "refiner_offer", "accept": true})]);
        assert_eq!((s.page, s.section.as_str()), (Page::Settings, "refiner"));
        assert!(s.edits.is_empty(), "nothing is shown as on before it is");
    });
}

#[gpui::test]
async fn enter_and_escape_both_decline_the_offer(cx: &mut TestAppContext) {
    for key in ["enter", "escape"] {
        let store = store(cx);
        poll(&store, cx, |s| s.refiner_offer = true);
        let window = open(&store, cx).await;
        // Drawn once more, with the offer on it.
        cx.update_window(window, |_, window, cx| {
            assert!(window.has_active_dialog(cx));
            window.draw(cx).clear(cx);
        })
        .unwrap();
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_keystrokes(window, key);
        // A focused button answers when the key comes up.
        cx.update_window(window, |_, window, cx| {
            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
        })
        .unwrap();
        cx.run_until_parked();
        store.read_with(cx, |s, _| {
            let declined = json!({"action": "refiner_offer", "accept": false});
            assert_eq!(s.sent, [declined], "{key}");
        });
    }
}

#[gpui::test]
fn opening_falco_elsewhere_goes_there_and_keeps_drafts(cx: &mut TestAppContext) {
    let store = store(cx);
    let mut go = |page: &str, section: &str| {
        store.update(cx, |s, cx| {
            s.edit("auto_space", "false".into(), cx);
            let route = Route {
                page: page.into(),
                section: section.into(),
            };
            s.route(&route, cx);
            assert_eq!(s.edits.len(), 1);
            (s.page, s.section.clone())
        })
    };
    assert_eq!(go("settings", "").1, "general");
    assert_eq!(
        go("settings", "refiner"),
        (Page::Settings, "refiner".into())
    );
    assert_eq!(
        go("settings", "nowhere"),
        (Page::Settings, "refiner".into())
    );
    assert_eq!(go("words", "").0, Page::Words);
    assert_eq!(go("about", ""), (Page::Settings, "updates".into()));
    assert_eq!(go("overview", "").0, Page::Dictations);
}

#[gpui::test]
async fn the_keyboard_reaches_pages_search_and_save(cx: &mut TestAppContext) {
    let store = store(cx);
    let window = open(&store, cx).await;
    cx.simulate_keystrokes(window, "ctrl-2");
    store.read_with(cx, |s, _| assert_eq!(s.page, Page::Words));
    cx.simulate_keystrokes(window, "ctrl-f");
    cx.simulate_input(window, "POST");
    store.read_with(cx, |s, _| assert_eq!(s.query(), "POST"));
    cx.simulate_keystrokes(window, "ctrl-,");
    store.read_with(cx, |s, _| {
        assert_eq!((s.page, s.query()), (Page::Settings, ""))
    });
    store.update(cx, |s, cx| s.edit("auto_space", "false".into(), cx));
    cx.simulate_keystrokes(window, "ctrl-s");
    store.read_with(cx, |s, _| assert_eq!(s.sent[0]["action"], "save_settings"));
}

#[test]
fn a_shortcut_is_a_modifier_with_a_letter_or_function_key() {
    let press = |keys: &'static str| {
        falco_ui::pages::settings::shortcut(&KeyDownEvent {
            keystroke: Keystroke::parse(keys).unwrap(),
            is_held: false,
            prefer_character_input: false,
        })
    };
    assert_eq!(press("ctrl-alt-c").as_deref(), Some("Ctrl+Alt+C"));
    assert_eq!(press("shift-f9").as_deref(), Some("Shift+F9"));
    for refused in ["c", "f9", "shift-c", "ctrl-1", "ctrl-enter"] {
        assert_eq!(press(refused), None, "{refused}");
    }
}

#[gpui::test]
async fn the_window_is_dark_unless_another_theme_is_chosen(cx: &mut TestAppContext) {
    let dark = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.update(|cx| cx.theme().is_dark())
    };
    // Nothing has been heard from the service yet, and the test desktop is light.
    let store = cx.update(|cx| cx.new(|_| Store::new(None)));
    open(&store, cx).await;
    assert!(dark(cx));
    poll(&store, cx, |_| {});
    assert!(dark(cx));
    for choice in ["light", "system"] {
        store.update(cx, |s, cx| s.edit("window_theme", choice.into(), cx));
        assert!(!dark(cx), "{choice}");
        store.update(cx, |s, cx| s.discard(cx));
        assert!(dark(cx));
    }
}
