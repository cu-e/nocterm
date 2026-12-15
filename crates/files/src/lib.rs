//! Explorer navigation, file dialogs and transfer presentation.
//! Browser generations, shared row selections, scan results and completion cursors remain private transition owners.
//!
//! Owns: independent pane views, acknowledged browser navigation, selection and pinned dialogs.
//! Shared path editors and navigation controls belong to nocterm-ui.
//! Does not own: native filesystem traversal/mutations, transfer execution or process spawning.
//! Ports used: `LocalFs`, `LocalMutations`, `RemoteFs`, `DirectoryReaders`, `TransferService`, `ProgramOpener`,
//! workspace `LocalTerminal` and the retained settings service handle.
//! Ports provided: `Panel`, `SettingsPageSpec` and the core `files.explorer` and
//! `files.transfers` contributions (`plugin::CORE`) and, behind `user-plugins`, the
//! `TransferCounts` provider of `transfers.counts` for user plugins. Settings section: explorer. Globals: none.
//! ExplorerSource supplies ordinary session files or a local folder for the
//! injected LocalFs. The folder is an initial location; navigation stays ordinary.
//! Invariants: native paths keep their original names; each pane rejects stale navigation;
//! accepted operations retain their original capability while later navigation proceeds.
mod activity;
mod dialogs;
mod host_capabilities;
mod local;
mod local_pane;
mod open;
mod operations;
pub mod plugin;
mod projection;
use nocterm_ui::directory as path_input;
mod registration;
mod remote;
mod remote_pane;
mod row;
mod selection;
mod settings;
mod settings_page;
mod statistics;
#[cfg(test)]
mod tests;
#[cfg(test)]
use nocterm_workspace::SessionContext;
mod transfers;

use gpui_kit::{
    AnyElement, AnyWindowHandle, App, Context, Entity, ExternalPaths, FocusHandle, Focusable,
    MouseButton, SharedString, Subscription, Task, WeakEntity, Window,
    component::{
        ActiveTheme as _, Disableable as _, ResizableState, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        menu::ContextMenuExt as _,
        resizable_panel, v_flex, v_resizable,
    },
    div,
    prelude::*,
    px, uniform_list,
};
#[cfg(test)]
use nocterm_session::{DirEntry, FsError};
use nocterm_session::{EntryKind, RemoteFs, fs::path};
use nocterm_transfers::{CollisionPolicy, DownloadRequest, UploadRequest};
use nocterm_ui::{ActiveDesign as _, IconName};
use nocterm_workspace::{
    ExplorerSource, FileDrag, Panel, RemoteFileDrag as RemotePaths, Workspace, WorkspaceEvent,
};
use operations::FileTarget;
use remote::{Browser, listing};
use selection::RowSelection;
use std::{path::PathBuf, rc::Rc, sync::Arc};

pub use host_capabilities::TransferCounts;
pub use registration::{
    Installed, OpenExplorerSettings, ShowTransfers, ToggleExplorer, install, register,
};
pub use settings::{
    ExplorerSettings, FILE_PLACEHOLDER, INDEXING_ENTRIES_RANGE, IndexingSettings, OpenRule,
    OpenSettings, Opener,
};
pub use settings_page::ExplorerPage;

/// Collaborators supplied by application composition.
#[derive(Clone)]
pub struct Deps {
    local: Arc<dyn nocterm_session::local_fs::LocalFs>,
    mutations: Arc<dyn nocterm_session::local_fs::LocalMutations>,
    transfers: Arc<dyn nocterm_transfers::TransferService>,
    opener: Arc<dyn nocterm_session::ProgramOpener>,
    directories: Arc<dyn nocterm_explorer::directory::DirectoryReaders>,
}
impl Deps {
    pub fn directory_readers(&self) -> Arc<dyn nocterm_explorer::directory::DirectoryReaders> {
        self.directories.clone()
    }
    pub fn new(
        local: Arc<dyn nocterm_session::local_fs::LocalFs>,
        mutations: Arc<dyn nocterm_session::local_fs::LocalMutations>,
        transfers: Arc<dyn nocterm_transfers::TransferService>,
        opener: Arc<dyn nocterm_session::ProgramOpener>,
        directories: Arc<dyn nocterm_explorer::directory::DirectoryReaders>,
    ) -> Self {
        Self {
            local,
            mutations,
            transfers,
            opener,
            directories,
        }
    }
}
/// Supplies the lazy Explorer page to the application Settings host.
pub fn settings_page(installed: &Installed) -> nocterm_ui::SettingsPageSpec {
    let settings = installed.settings().clone();
    let directories = installed.directories().clone();
    nocterm_ui::SettingsPageSpec::new("explorer", "Explorer", move |window, cx| {
        cx.new(|cx| {
            ExplorerPage::new(settings.clone(), window, cx)
                .with_local_directories(directories.local())
        })
    })
    .with_icon(IconName::FolderTree)
    .with_viewport()
}

use gpui_kit::EventEmitter;
use local_pane::LocalPane;
use remote_pane::RemotePane;
#[derive(Clone)]
struct PaneHost {
    installed: Installed,
    workspace: WeakEntity<Workspace>,
    window: AnyWindowHandle,
}
enum PaneIntent {
    Upload {
        sources: Arc<[PathBuf]>,
        destination: Option<String>,
        source: Option<Box<ExplorerSource>>,
    },
    Download {
        files: RemotePaths,
        destination: Option<PathBuf>,
    },
    Collision(CollisionPolicy),
    Changed,
}
pub struct FilesPanel {
    focus: FocusHandle,
    local: Entity<LocalPane>,
    remote: Entity<RemotePane>,
    activity: activity::Activity,
    divider: Entity<ResizableState>,
    collisions: CollisionPolicy,
    window: AnyWindowHandle,
    _subscriptions: Vec<Subscription>,
    installed: Installed,
}
/// A directory listing as presented by Explorer; paths retain native identity.
#[derive(Clone, Debug)]
pub struct ListingState<P> {
    path: Option<P>,
    requested: Option<P>,
    names: Vec<String>,
    selected: Vec<usize>,
    loading: bool,
    error: Option<String>,
    statistics: String,
}
impl<P: Clone> ListingState<P> {
    pub fn path(&self) -> Option<P> {
        self.path.clone()
    }
    pub fn requested(&self) -> Option<P> {
        self.requested.clone()
    }
}
impl<P> ListingState<P> {
    pub fn names(&self) -> &[String] {
        &self.names
    }
    pub fn selected(&self) -> &[usize] {
        &self.selected
    }
    pub fn loading(&self) -> bool {
        self.loading
    }
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub fn statistics(&self) -> &str {
        &self.statistics
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteAccess {
    NoSession,
    Disconnected,
    Unsupported,
    Available,
}
impl FilesPanel {
    /// Starts local navigation without changing the remote session.
    pub fn navigate_local(&mut self, directory: PathBuf, cx: &mut Context<Self>) {
        self.local
            .update(cx, |local, cx| local.load_local(directory, cx));
    }
    /// Starts remote navigation; `None` resolves the connected host's home.
    pub fn navigate_remote(&mut self, directory: Option<String>, cx: &mut Context<Self>) {
        self.remote
            .update(cx, |remote, cx| remote.load(directory, cx));
    }
    pub fn local_listing(&self, cx: &App) -> ListingState<PathBuf> {
        self.local.read(cx).listing()
    }
    pub fn remote_listing(&self, cx: &App) -> ListingState<String> {
        self.remote.read(cx).listing()
    }
    pub fn remote_access(&self, cx: &App) -> RemoteAccess {
        self.remote.read(cx).access()
    }
    fn new(
        installed: Installed,
        workspace: Entity<Workspace>,
        source: Option<ExplorerSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let host = PaneHost {
            installed: installed.clone(),
            workspace: workspace.downgrade(),
            window: window.window_handle(),
        };
        let local = cx.new(|cx| LocalPane::new(&installed, host.clone(), window, cx));
        if let Some(directory) = source
            .as_ref()
            .filter(|source| source.is_local())
            .and_then(ExplorerSource::initial_directory)
        {
            local.update(cx, |local, cx| local.follow(directory.into(), cx));
        }
        let remote = cx.new(|cx| RemotePane::new(host, source, window, cx));
        let local_events = cx.subscribe(&local, |this, _, event, cx| this.intent(event, cx));
        let remote_events = cx.subscribe(&remote, |this, _, event, cx| this.intent(event, cx));
        let workspace_events = cx.subscribe(&workspace, |this, workspace, event, cx| match event {
            WorkspaceEvent::ActiveSessionChanged
            | WorkspaceEvent::ContextChanged
            | WorkspaceEvent::SurfaceItemsChanged(_)
            | WorkspaceEvent::PanelSelectionChanged
            | WorkspaceEvent::PanelVisibilityChanged => {
                Self::follow_workspace(workspace.downgrade(), cx);
            }
            WorkspaceEvent::LocalDirectoryChanged => this.local.update(cx, |_, cx| cx.notify()),
            _ => {}
        });
        let transfer_events = cx.observe(installed.projection(), |this, _, cx| {
            this.transfers_changed(cx)
        });
        let weak = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = weak.update(cx, |this, cx| this.transfers_changed(cx));
        });
        Self {
            focus: cx.focus_handle(),
            local,
            remote,
            activity: activity::Activity::default(),
            divider: cx.new(|_| ResizableState::default()),
            collisions: CollisionPolicy::Skip,
            window: window.window_handle(),
            _subscriptions: vec![
                local_events,
                remote_events,
                workspace_events,
                transfer_events,
            ],
            installed,
        }
    }
    fn follow_workspace(workspace: gpui_kit::WeakEntity<Workspace>, cx: &mut Context<Self>) {
        let panel = cx.entity().downgrade();
        cx.defer(move |cx| {
            let Some(workspace) = workspace.upgrade() else {
                return;
            };
            let workspace = workspace.read(cx);
            let visible = workspace
                .is_registered(&plugin::EXPLORER.id)
                .then(|| workspace.panel_is_open(&plugin::EXPLORER.id));
            let source = workspace.explorer_source(cx);
            let _ = panel.update(cx, |this, cx| {
                if visible == Some(false) {
                    this.set_visible(false, cx);
                }
                if let Some(directory) = this
                    .remote
                    .update(cx, |remote, cx| remote.follow(source, cx))
                {
                    this.local
                        .update(cx, |local, cx| local.follow(directory, cx));
                }
                if visible == Some(true) {
                    this.set_visible(true, cx);
                }
            });
        });
    }
    fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.local
            .update(cx, |local, cx| local.set_visible(visible, cx));
        self.remote
            .update(cx, |remote, cx| remote.set_visible(visible, cx));
    }
    #[cfg(test)]
    fn new_presented(
        installed: Installed,
        workspace: Entity<Workspace>,
        source: Option<ExplorerSource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self::new(installed, workspace, source, window, cx);
        panel.set_visible(true, cx);
        panel
    }
    fn intent(&mut self, event: &PaneIntent, cx: &mut Context<Self>) {
        match event {
            PaneIntent::Changed => self.synchronize(&[], cx),
            PaneIntent::Collision(policy) => {
                self.collisions = *policy;
                self.synchronize(&[], cx);
            }
            PaneIntent::Upload {
                sources,
                destination,
                source,
            } => {
                let result = source
                    .as_ref()
                    .and_then(|source| {
                        Some((
                            source.filesystem()?,
                            source.address()?,
                            destination.clone()?,
                        ))
                    })
                    .map(|(fs, host, destination)| {
                        self.installed.transfers().enqueue(UploadRequest {
                            sources: sources.to_vec(),
                            host,
                            destination,
                            fs,
                            collisions: self.collisions,
                        })
                    })
                    .transpose();
                self.report_queue(
                    result.map(|v| v.is_some()),
                    "Connect to a server and open a remote directory before uploading.",
                    cx,
                );
            }
            PaneIntent::Download { files, destination } => {
                let destination = destination.clone().or_else(|| {
                    let local = self.local.read(cx);
                    local
                        .ready()
                        .then(|| local.directory().map(ToOwned::to_owned))
                        .flatten()
                });
                let result = destination
                    .map(|local_destination| {
                        self.installed
                            .transfers()
                            .enqueue_download(DownloadRequest {
                                sources: files.sources.to_vec(),
                                host: files.host.clone(),
                                local_destination,
                                fs: files.fs.clone(),
                                collisions: self.collisions,
                            })
                    })
                    .transpose();
                self.report_queue(
                    result.map(|v| v.is_some()),
                    "Open a local directory before downloading.",
                    cx,
                );
            }
        }
    }
    fn report_queue(
        &self,
        result: Result<bool, nocterm_transfers::TransferError>,
        unavailable: &'static str,
        cx: &mut Context<Self>,
    ) {
        let error = match result {
            Ok(true) => return,
            Ok(false) => unavailable.to_owned(),
            Err(error) => error.to_string(),
        };
        let _ = self.window.update(cx, |_, window, cx| {
            nocterm_ui::notice::error_action(
                window,
                cx,
                "files-enqueue",
                "Could not queue transfer",
                error,
                "Open Transfers",
                |window, cx| {
                    window.defer(cx, |window, cx| {
                        window.dispatch_action(Box::new(ShowTransfers), cx)
                    })
                },
            );
        });
    }
    fn synchronize(&mut self, finished: &[&nocterm_transfers::Progress], cx: &mut Context<Self>) {
        let jobs = self.installed.projection().read(cx).entries().clone();
        self.local.update(cx, |local, cx| {
            local.transfers(
                jobs.iter()
                    .filter(|job| {
                        job.direction == nocterm_transfers::TransferDirection::Download
                            && !job.state.finished()
                    })
                    .cloned()
                    .collect(),
                finished,
                cx,
            )
        });
        let ready = self.local.read(cx).ready();
        self.remote.update(cx, |remote, cx| {
            remote.transfers(&jobs, finished, ready, self.collisions, cx)
        });
    }
    fn transfers_changed(&mut self, cx: &mut Context<Self>) {
        let snapshot = self.installed.projection().read(cx).entries().clone();
        let (changed, finished) = self.activity.update(&snapshot);
        if changed {
            self.synchronize(&finished, cx);
        }
    }
}
/// Current published indexing policy from this installation.
fn indexing(installed: &Installed, cx: &App) -> crate::IndexingSettings {
    installed
        .settings()
        .setting::<crate::ExplorerSettings>(cx)
        .indexing
        .clone()
}
impl Focusable for FilesPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl Panel for FilesPanel {
    fn title(&self, _: &App) -> SharedString {
        "Explorer".into()
    }
    fn icon(&self, _: &App) -> IconName {
        IconName::FolderTree
    }
}
impl Render for FilesPanel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus).min_h_0().child(
            v_resizable("explorer-divider")
                .with_state(&self.divider)
                .child(
                    resizable_panel()
                        .size_range(px(120.)..px(4000.))
                        .child(self.remote.clone()),
                )
                .child(
                    resizable_panel()
                        .size_range(px(140.)..px(4000.))
                        .child(self.local.clone()),
                ),
        )
    }
}
