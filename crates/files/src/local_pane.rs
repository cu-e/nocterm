//! The Explorer's local half: browsing this computer.
use super::*;
use gpui_kit::base::{ElementExt as _, TestSupportExt as _};
use row::ExplorerRow;

use nocterm_session::local_fs::{BrowsePurpose, LocalFs, LocalMutations};
use nocterm_transfers::Progress;
struct LocalPorts {
    fs: Arc<dyn LocalFs>,
    mutations: Arc<dyn LocalMutations>,
}
#[derive(Default)]
struct LocalBrowser {
    generation: u64,
    path: Option<PathBuf>,
    requested: Option<PathBuf>,
    rows: local::LocalRows,
    selection: RowSelection<PathBuf>,
    loading: bool,
    error: Option<String>,
    counter: statistics::Counter,
    home: Option<PathBuf>,
}

enum InitialDirectory {
    Home,
    Configured(PathBuf),
}
pub(super) struct LocalPane {
    browser: LocalBrowser,
    path: Entity<path_input::PathInput>,
    _subscription: Subscription,
    task: Option<Task<()>>,
    statistics_reported: bool,
    stale: bool,
    visible: bool,
    initial_directory: Option<InitialDirectory>,
    pending_directory: Option<PathBuf>,
    ports: LocalPorts,
    host: PaneHost,
    activity: Vec<Progress>,
}
impl EventEmitter<PaneIntent> for LocalPane {}
impl LocalPane {
    pub(super) fn new(
        installed: &Installed,
        host: PaneHost,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let path =
            cx.new(|cx| path_input::PathInput::new(installed.directories().local(), window, cx));
        let subscription = cx.subscribe(&path, |this, _, event: &path_input::Navigate, cx| {
            if let path_input::Directory::Local(path) = &event.directory {
                this.load_local_with_navigation(path.clone(), event.mode, cx);
            }
        });
        let initial_directory = installed
            .settings()
            .setting::<nocterm_session::LocalShellSettings>(cx)
            .cwd
            .clone()
            .map_or(InitialDirectory::Home, |path| {
                InitialDirectory::Configured(PathBuf::from(path))
            });
        Self {
            browser: LocalBrowser::default(),
            path,
            _subscription: subscription,
            task: None,
            statistics_reported: false,
            stale: false,
            visible: false,
            initial_directory: Some(initial_directory),
            pending_directory: None,
            ports: LocalPorts {
                fs: installed.local().clone(),
                mutations: installed.mutations().clone(),
            },
            host,
            activity: Vec::new(),
        }
    }
    pub(super) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible == visible {
            return;
        }
        self.visible = visible;
        if !visible {
            return;
        }
        if let Some(directory) = self.pending_directory.take() {
            self.load_local(directory, cx);
        }
        if let Some(initial) = self.initial_directory.take()
            && self.browser.requested.is_none()
        {
            let directory = match initial {
                InitialDirectory::Home => None,
                InitialDirectory::Configured(directory) => Some(directory),
            };
            self.resolve_home(directory, cx);
        }
        self.refresh_if_stale(cx);
    }
    pub(super) fn follow(&mut self, directory: PathBuf, cx: &mut Context<Self>) {
        if self.visible {
            self.load_local(directory, cx);
        } else {
            self.pending_directory = Some(directory);
        }
    }
    fn resolve_home(&mut self, initial: Option<PathBuf>, cx: &mut Context<Self>) {
        self.browser.loading = true;
        cx.notify();
        let local = self.ports.fs.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let home = cx
                .background_executor()
                .spawn(async move { local.home() })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.browser.home = home.ok().flatten();
                if this.browser.requested.is_some() {
                    return;
                }
                this.browser.loading = false;
                if this.pending_directory.is_none()
                    && let Some(path) = initial.or_else(|| this.browser.home.clone())
                {
                    this.follow(path, cx);
                }
                if !this.browser.loading {
                    cx.notify();
                }
            });
        }));
    }
    pub(super) fn listing(&self) -> ListingState<PathBuf> {
        ListingState {
            path: self.browser.path.clone(),
            requested: self.browser.requested.clone(),
            names: self
                .browser
                .rows
                .entries()
                .iter()
                .map(|entry| entry.name.to_string_lossy().into_owned())
                .collect(),
            selected: self.browser.selection.indices().collect(),
            loading: self.browser.loading,
            error: self.browser.error.clone(),
            statistics: statistics::summary(self.browser.counter.shown()),
        }
    }
    pub(super) fn directory(&self) -> Option<&std::path::Path> {
        self.browser.path.as_deref()
    }
    pub(super) fn ready(&self) -> bool {
        self.browser.path.is_some() && !self.browser.loading
    }
    pub(super) fn transfers(
        &mut self,
        jobs: Vec<Progress>,
        finished: &[&Progress],
        cx: &mut Context<Self>,
    ) {
        if self.browser.path.as_ref().is_some_and(|shown| {
            finished
                .iter()
                .any(|job| activity::changes_local(job, shown))
        }) {
            self.stale = true;
        }
        if self.activity != jobs {
            self.activity = jobs;
            cx.notify();
        }
        self.refresh_if_stale(cx);
    }
    fn refresh_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.visible
            && self.stale
            && !self.browser.loading
            && let Some(shown) = self.browser.path.clone()
        {
            self.load_local(shown, cx);
        }
    }
    fn refresh_after_mutation(&self, cx: &Context<Self>) -> dialogs::Refresh {
        let pane = cx.entity().downgrade();
        let generation = self.browser.generation;
        Rc::new(move |cx| {
            let _ = pane.update(cx, |this, cx| {
                if this.browser.generation == generation
                    && let Some(path) = this.browser.path.clone()
                {
                    if this.visible {
                        this.load_local(path, cx);
                    } else {
                        this.stale = true;
                    }
                }
            });
        })
    }
    fn show_statistics(&mut self, statistics: statistics::Statistics, cx: &mut Context<Self>) {
        if !self.browser.counter.apply(statistics) {
            return;
        }
        cx.notify();
        let statistics = self.browser.counter.shown();
        if !statistics.complete || statistics.inaccessible == 0 || self.statistics_reported {
            return;
        }
        self.statistics_reported = true;
        let Some(path) = self.browser.path.clone() else {
            return;
        };
        let message = statistics.errors.first().cloned().unwrap_or_else(|| {
            format!(
                "{} paths could not be scanned; folder size is partial.",
                statistics.inaccessible
            )
        });
        let generation = self.browser.generation;
        let panel = cx.entity().downgrade();
        let _ = self.host.window.update(cx, |_, window, cx| {
            nocterm_ui::notice::warning_action(
                window,
                cx,
                "files-partial-statistics",
                "Folder size is partial",
                message,
                "Recalculate",
                move |_, cx| {
                    let _ = panel.update(cx, |this, cx| {
                        if this.browser.generation == generation
                            && this.browser.path.as_ref() == Some(&path)
                        {
                            this.load_local(path.clone(), cx);
                        }
                    });
                },
            );
        });
    }
}
impl LocalPane {
    pub(super) fn load_local(&mut self, directory: PathBuf, cx: &mut Context<Self>) {
        self.load_local_with_navigation(directory, path_input::NavigationMode::CloseEditor, cx);
    }

    pub(super) fn load_local_with_navigation(
        &mut self,
        directory: PathBuf,
        mode: path_input::NavigationMode,
        cx: &mut Context<Self>,
    ) {
        self.path
            .update(cx, |input, cx| input.begin_navigation_with_mode(mode, cx));
        self.pending_directory = None;
        self.stale = false;
        let cancel = self.browser.counter.restart();
        self.browser.generation = self.browser.generation.wrapping_add(1);
        let generation = self.browser.generation;
        self.browser.loading = true;
        self.browser.error = None;
        self.browser.requested = Some(directory.clone());
        self.statistics_reported = false;
        cx.emit(PaneIntent::Changed);
        let indexing = indexing(&self.host.installed, cx);
        cx.notify();
        let window = self.host.window;
        let local = self.ports.fs.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let path = directory.clone();
            let result = cx
                .background_executor()
                .spawn(async move {
                    local
                        .browse_entries(&path, Default::default(), &cancel, BrowsePurpose::Files)
                        .map(local::LocalRows::from)
                })
                .await;
            let error = this
                .update(cx, |this, cx| {
                    this.finish_navigation(generation, &directory, result, indexing, cx)
                })
                .ok()
                .flatten();
            if let Some(error) = error {
                let panel = this.clone();
                let _ = window.update(cx, |_, window, cx| {
                    nocterm_ui::notice::error_action(
                        window,
                        cx,
                        "files-local-list",
                        "Could not load local directory",
                        error,
                        "Retry",
                        move |_, cx| {
                            let _ = panel.update(cx, |this, cx| {
                                if this.browser.generation == generation {
                                    this.load_local(directory.clone(), cx);
                                }
                            });
                        },
                    );
                });
            }
        }));
    }

    fn finish_navigation(
        &mut self,
        generation: u64,
        directory: &std::path::Path,
        result: nocterm_session::local_fs::LocalResult<local::LocalRows>,
        indexing: IndexingSettings,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        if self.browser.generation != generation {
            return None;
        }
        self.browser.loading = false;
        match result {
            Ok(rows) => {
                let home = self.browser.home.clone();
                let skip = statistics::local_skip(directory, home.as_deref(), &indexing);
                self.path.update(cx, |input, cx| {
                    input.accept(
                        path_input::Directory::Local(directory.to_owned()),
                        home.map(path_input::Directory::Local),
                        cx,
                    )
                });
                self.browser.path = Some(directory.to_owned());
                self.browser.rows = rows;
                self.browser.selection.clear();
                if let Some(skip) = skip {
                    let kinds = self.browser.rows.entries().iter().map(|entry| entry.kind);
                    self.browser.counter.set(statistics::shallow(kinds, skip));
                } else {
                    self.count_local(directory.to_owned(), indexing, cx);
                }
            }
            Err(error) => {
                self.path.update(cx, |input, cx| {
                    input.navigation_failed(error.to_string(), cx)
                });
                self.browser.error = Some(error.to_string());
            }
        }
        cx.notify();
        cx.emit(PaneIntent::Changed);
        self.browser.error.clone()
    }

    fn count_local(
        &mut self,
        directory: PathBuf,
        indexing: IndexingSettings,
        cx: &mut Context<Self>,
    ) {
        let local = self.ports.fs.clone();
        self.browser.counter.run(
            move |cancel, progress| async move {
                statistics::scan_local(local.as_ref(), &directory, &indexing, &cancel, &progress)
            },
            Self::show_statistics,
            cx,
        );
    }

    pub(super) fn select_local(
        &mut self,
        ix: usize,
        event: &gpui_kit::MouseDownEvent,
        cx: &mut Context<Self>,
    ) {
        self.browser.selection.click(
            ix,
            event.modifiers.shift,
            event.modifiers.control || event.modifiers.platform,
        );
        if event.click_count == 2
            && let Some(entry) = self
                .browser
                .rows
                .entries()
                .get(ix)
                .filter(|e| e.kind == EntryKind::Directory && !e.is_symlink)
        {
            self.load_local(self.browser.rows.path(entry), cx);
        } else if event.click_count == 2
            && let Some(entry) = self
                .browser
                .rows
                .entries()
                .get(ix)
                .filter(|e| e.kind == EntryKind::File)
        {
            let target =
                FileTarget::local(self.browser.rows.path(entry), self.ports.mutations.clone());
            open::later(
                target,
                self.host.workspace.clone(),
                self.host.installed.clone(),
                self.host.window,
                cx,
            );
        } else {
            cx.notify();
        }
    }

    fn select_for_menu(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.browser.selection.context_click(ix) {
            cx.notify();
        }
    }

    pub(super) fn render_local_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let rows = &self.browser.rows;
        let entry = &rows.entries()[ix];
        let path = rows.path(entry);
        let paths = self.browser.selection.paths_for_row(ix, |index| {
            rows.entries().get(index).map(|entry| {
                if index == ix {
                    path.clone()
                } else {
                    rows.path(entry)
                }
            })
        });
        let visual = ExplorerRow::local(entry, self.browser.selection.contains(ix), cx);
        let source = nocterm_ui::DragSource::default();
        let directory = entry.kind == EntryKind::Directory && !entry.is_symlink;
        let mutations = self.ports.mutations.clone();
        let target = FileTarget::local(path.clone(), mutations.clone());
        let drag_paths = paths.clone();
        let refresh = self.refresh_after_mutation(cx);
        let workspace = self.host.workspace.clone();
        let installed = self.host.installed.clone();
        let folder = entry.kind == EntryKind::Directory;
        let enabled = !self.browser.loading;
        visual
            .render(false, cx)
            .id(("local-entry", ix))
            .test_support()
            .on_prepaint({
                let source = source.clone();
                move |bounds, window, _| source.capture(bounds, window)
            })
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event, _, cx| this.select_local(ix, event, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| this.select_for_menu(ix, cx)),
            )
            .on_drag(FileDrag::Local(drag_paths), move |_, _, _, cx| {
                cx.stop_propagation();
                let visual = visual.clone();
                cx.new(|_| source.preview(move |_, cx| visual.render(true, cx).into_any_element()))
            })
            .when(directory, |row| Self::download_target(row, path, cx))
            .context_menu(move |menu, _, cx| {
                let mutations = mutations.clone();
                let selected = dialogs::targets_for_paths(paths.clone(), move |path| {
                    FileTarget::local(path, mutations.clone())
                });
                let menu = dialogs::menu(menu, target.clone(), selected, refresh.clone(), enabled);
                open::menu_items(
                    menu,
                    &target,
                    folder,
                    workspace.clone(),
                    installed.clone(),
                    cx,
                )
            })
            .into_any_element()
    }

    fn download_target<E: StatefulInteractiveElement>(
        row: E,
        destination: PathBuf,
        cx: &mut Context<Self>,
    ) -> E {
        row.can_drop(|drag, _, _| {
            matches!(drag.downcast_ref::<FileDrag>(), Some(FileDrag::Remote(_)))
        })
        .drag_over::<FileDrag>(|style, _, _, cx| {
            style
                .bg(cx.theme().accent)
                .border_1()
                .border_color(cx.theme().primary)
        })
        .on_drop(cx.listener(move |_, files: &FileDrag, _, cx| {
            cx.stop_propagation();
            if let FileDrag::Remote(files) = files {
                cx.emit(PaneIntent::Download {
                    files: files.clone(),
                    destination: Some(destination.clone()),
                });
            }
        }))
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_1()
            .child(div().flex_1().text_sm().child("Local"))
            .child(path_input::DirectoryNavigation::new(
                "local",
                !self.browser.loading,
                self.browser
                    .path
                    .as_deref()
                    .and_then(|path| path.parent())
                    .is_some(),
                {
                    let pane = cx.entity().downgrade();
                    move |action, _, cx| {
                        let _ = pane.update(cx, |pane, cx| {
                            let directory = match action {
                                path_input::NavigationAction::Home => pane.browser.home.clone(),
                                path_input::NavigationAction::Up => pane
                                    .browser
                                    .path
                                    .as_deref()
                                    .and_then(|path| path.parent())
                                    .map(ToOwned::to_owned),
                                path_input::NavigationAction::Refresh => {
                                    pane.browser.requested.clone()
                                }
                            };
                            if let Some(directory) = directory {
                                pane.load_local(directory, cx);
                            }
                        });
                    }
                },
            ))
    }
    fn footer(&self, cwd: Option<PathBuf>, cx: &mut Context<Self>) -> impl IntoElement {
        let information = statistics::summary(self.browser.counter.shown());
        v_flex()
            .gap_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .py_2()
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(information),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_1()
                    .child(
                        Button::new("explorer-to-terminal")
                            .small()
                            .ghost()
                            .icon(IconName::ArrowDown)
                            .tooltip("Explorer → Local terminal")
                            .disabled(self.browser.path.is_none())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if let (Some(path), Some(workspace)) =
                                    (this.browser.path.clone(), this.host.workspace.upgrade())
                                {
                                    let result = workspace.update(cx, |workspace, cx| {
                                        workspace.change_local_directory(path, window, cx)
                                    });
                                    if let Err(error) = result {
                                        nocterm_ui::notice::error(
                                            window,
                                            cx,
                                            "files-shell-directory",
                                            "Could not change shell directory",
                                            error.to_string(),
                                        );
                                    }
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new("terminal-to-explorer")
                            .small()
                            .ghost()
                            .icon(IconName::ArrowUp)
                            .tooltip("Local terminal → Explorer")
                            .disabled(cwd.is_none())
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(path) =
                                    this.host.workspace.upgrade().and_then(|workspace| {
                                        workspace.read(cx).local_terminal_cwd(cx)
                                    })
                                {
                                    this.load_local(path, cx);
                                }
                            })),
                    ),
            )
    }
    pub(super) fn render_local(&self, cx: &mut Context<Self>) -> AnyElement {
        let cwd = self
            .host
            .workspace
            .upgrade()
            .and_then(|workspace| workspace.read(cx).local_terminal_cwd(cx));
        v_flex()
            .id("local-browser")
            .overflow_hidden()
            .size_full()
            .min_h_0()
            .gap_1()
            .px_2()
            .pt_2()
            .child(self.toolbar(cx))
            .child(self.path.clone())
            .when(self.browser.loading, |p| {
                p.child(div().text_sm().child("Loading directory…"))
            })
            .when_some(self.browser.error.as_ref(), |p, e| {
                p.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(e.clone()),
                )
            })
            .when(
                !self.browser.loading
                    && self.browser.rows.entries().is_empty()
                    && self.browser.error.is_none(),
                |p| {
                    p.child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("This directory is empty."),
                    )
                },
            )
            .child(
                uniform_list(
                    "local-file-list",
                    self.browser.rows.entries().len(),
                    cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                        range
                            .map(|ix| this.render_local_row(ix, cx))
                            .collect::<Vec<_>>()
                    }),
                )
                .flex_1()
                .min_h_0(),
            )
            .children(activity::strip("local-transfers", self.activity.iter(), cx))
            .child(self.footer(cwd, cx))
            .can_drop(|drag, _, _| {
                matches!(drag.downcast_ref::<FileDrag>(), Some(FileDrag::Remote(_)))
            })
            .drag_over::<FileDrag>(|style, _, _, cx| {
                style
                    .bg(cx.theme().accent)
                    .border_1()
                    .border_color(cx.theme().primary)
            })
            .on_drop(cx.listener(|_, files: &FileDrag, _, cx| {
                cx.stop_propagation();
                if let FileDrag::Remote(files) = files {
                    cx.emit(PaneIntent::Download {
                        files: files.clone(),
                        destination: None,
                    });
                }
            }))
            .into_any_element()
    }
}

impl Render for LocalPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_local(cx)
    }
}
