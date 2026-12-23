//! Updating Falco, and keeping a copy of its setup.
use crate::store::Confirm;
use crate::theme::tokens;
use crate::ui::{SEMIBOLD, heading, hint, rule, small};
use crate::window::Dashboard;
use gpui::{AnyElement, Context, PathPromptOptions, div, prelude::*, px};
use gpui_component::Disableable as _;
use serde_json::json;
use std::path::{Path, PathBuf};

fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| "/".into(), PathBuf::from)
}

impl Dashboard {
    pub(super) fn versions(&self, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let shot = &self.store.read(cx).snapshot;
        let idle = !shot.job.busy;
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(heading(format!("Falco {}", shot.version)))
                    .child(hint(
                        "Your settings and models are kept when you update.",
                        t,
                    )),
            )
            .child(
                small("check-updates", "Check for updates")
                    .disabled(!idle)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.act(json!({"action": "check_updates"}), cx)
                    })),
            )
            .child(
                small("install-update", "Update")
                    .disabled(!idle)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let ask = Confirm {
                        title: "Install the latest version?".into(),
                        detail:
                            "Falco downloads it now. Quit and reopen Falco afterwards to use it."
                                .into(),
                        verb: "Install",
                        danger: false,
                        request: json!({"action": "install_update"}),
                    };
                        this.confirm(ask, window, cx);
                    })),
            )
            .into_any_element()
    }

    pub(super) fn backups(&self, cx: &Context<Self>) -> AnyElement {
        let t = tokens(cx);
        let shot = &self.store.read(cx).snapshot;
        let idle = !shot.job.busy;
        let points = shot
            .restore_points
            .iter()
            .enumerate()
            .map(|(index, point)| {
                let (label, path) = (point.label.clone(), point.path.clone());
                div().child(rule(t)).child(
                    div()
                        .py(px(8.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(point.label.clone())
                        .child(
                            small(("restore", index), "Restore")
                                .disabled(!idle)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.confirm(restore(&label, &path), window, cx);
                                })),
                        ),
                )
            });
        div()
            .flex()
            .flex_col()
            .gap(px(36.))
            .child(
                div()
                    .child(heading("Backup"))
                    .child(hint(
                        "A file with your settings, words, snippets and usage counts. Models are not in it.",
                        t,
                    ))
                    .child(
                        div()
                            .pt(px(12.))
                            .flex()
                            .gap(px(8.))
                            .child(small("save-backup", "Save a backup").disabled(!idle).on_click(
                                cx.listener(|this, _, _, cx| this.save_backup(cx)),
                            ))
                            .child(
                                small("open-backup", "Restore from a file")
                                    .disabled(!idle)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_backup(window, cx);
                                    })),
                            ),
                    ),
            )
            .child(
                div()
                    .child(heading("Earlier settings"))
                    .child(hint(
                        "Falco keeps a copy each time your settings change.",
                        t,
                    ))
                    .child(div().h(px(8.)))
                    .children(points)
                    .when(shot.restore_points.is_empty(), |el| {
                        el.child(rule(t)).child(hint("No copies yet.", t).py(px(12.)))
                    }),
            )
            .child(
                div()
                    .child(rule(t))
                    .child(
                        div()
                            .pt(px(16.))
                            .font_weight(SEMIBOLD)
                            .child("Speech never leaves this computer."),
                    )
                    .child(hint(
                        "No account, no cloud. Falco for Linux is open source under the MIT license \
                         and is built on TuxTalk and Phonon. Models keep their own licenses.",
                        t,
                    )),
            )
            .into_any_element()
    }

    fn save_backup(&mut self, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_new_path(&home(), Some("falco-backup.json"));
        cx.spawn(async move |this, cx| {
            let chosen = answer.await;
            let _ = this.update(cx, |this, cx| match chosen {
                Ok(Ok(Some(path))) => {
                    this.act(
                        json!({"action": "backup", "path": path.to_string_lossy()}),
                        cx,
                    );
                }
                Ok(Err(_)) => this.no_picker(cx),
                _ => {}
            });
        })
        .detach();
    }

    fn open_backup(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Restore".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let chosen = answer.await;
            let _ = this.update_in(cx, |this, window, cx| match chosen {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.first() {
                        let name = path.file_name().unwrap_or(Path::new("").as_os_str());
                        let ask = restore(&name.to_string_lossy(), &path.to_string_lossy());
                        this.confirm(ask, window, cx);
                    }
                }
                Ok(Err(_)) => this.no_picker(cx),
                _ => {}
            });
        })
        .detach();
    }

    fn no_picker(&mut self, cx: &mut Context<Self>) {
        self.store.update(cx, |store, cx| {
            store.say(
                "Your desktop could not open its file chooser. Install xdg-desktop-portal and try again.",
                true,
                cx,
            );
        });
    }
}

fn restore(label: &str, path: &str) -> Confirm {
    Confirm {
        title: format!("Restore {label}?"),
        detail:
            "It replaces your current settings, words and snippets. A copy of those is kept first."
                .into(),
        verb: "Restore",
        danger: false,
        request: json!({"action": "restore", "path": path, "confirmed": true}),
    }
}
