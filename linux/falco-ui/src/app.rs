//! Starting the window, following the bridge, and closing without losing edits.
use crate::VERSION;
use crate::assets::Assets;
use crate::bridge::Bridge;
use crate::instance::{self, Route};
use crate::store::Store;
use crate::{theme, window};
use futures::StreamExt as _;
use futures::channel::mpsc::unbounded;
use gpui::{App, AppContext as _, AsyncApp, Entity, QuitMode, WindowHandle};
use gpui_component::Root;
use std::cell::RefCell;
use std::rc::Rc;

type OpenWindow = Rc<RefCell<Option<WindowHandle<Root>>>>;

/// Everything a window needs before it is drawn.
pub fn prepare(cx: &mut App) {
    gpui_component::init(cx);
    theme::load_fonts(cx);
    theme::apply(cx.window_appearance().into(), cx);
    window::bind_keys(cx);
}

/// Bring the window forward, opening it again if it was closed.
async fn show(store: &Entity<Store>, current: &OpenWindow, cx: &mut AsyncApp) {
    let open = *current.borrow();
    if let Some(handle) = open
        && handle
            .update(cx, |_, window, _| window.activate_window())
            .is_ok()
    {
        return;
    }
    let opening = cx.update(|cx| window::open(store.clone(), cx));
    let handle = match opening.await {
        Ok(handle) => handle,
        Err(error) => {
            eprintln!("Falco's window could not be opened: {error}");
            cx.update(|cx| cx.quit());
            return;
        }
    };
    *current.borrow_mut() = Some(handle);
    let (store, current) = (store.clone(), current.clone());
    let _ = handle.update(cx, |_, window, cx| {
        theme::follow_desktop(window, cx);
        window.activate_window();
        store.read(cx).set_window_open(true);
        window.on_window_should_close(cx, move |_, cx| {
            *current.borrow_mut() = None;
            window::closing(&store, cx);
            true
        });
    });
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version") {
        println!("{VERSION}");
        return;
    }
    let route = Route::from_args(&args);
    let instance = match instance::claim(&route) {
        Ok(Some(instance)) => instance,
        Ok(None) => return,
        Err(error) => {
            eprintln!("Falco can't use its runtime folder: {error}");
            std::process::exit(1);
        }
    };
    let (updates, mut from_bridge) = unbounded();
    let (routes, mut from_routes) = unbounded();
    if let Err(error) = instance.listen(routes) {
        eprintln!("Opening Falco again won't raise this window: {error}");
    }
    gpui_platform::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            prepare(cx);
            let bridge = Bridge::start(updates);
            let store = cx.new(|_| Store::new(Some(bridge)));
            store.update(cx, |store, cx| store.route(&route, cx));

            let followed = store.clone();
            cx.spawn(async move |cx| {
                while let Some(update) = from_bridge.next().await {
                    followed.update(cx, |store, cx| store.update(update, cx));
                }
            })
            .detach();

            cx.spawn(async move |cx| {
                let current = OpenWindow::default();
                show(&store, &current, cx).await;
                while let Some(route) = from_routes.next().await {
                    store.update(cx, |store, cx| store.route(&route, cx));
                    show(&store, &current, cx).await;
                }
            })
            .detach();
        });
    drop(instance);
}
