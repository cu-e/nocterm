# Feature layer

Part of the [architecture overview](../ARCHITECTURE.md).

Features depend on shared contracts and never on other features or the SSH
adapter. Feature crates use the service, UI, domain and foundation
layers: `nocterm-terminal`, `nocterm-connections`, `nocterm-settings-ui`,
`nocterm-files`, `nocterm-snippets-ui`, `nocterm-monitor-ui`,
`nocterm-containers-ui`, `nocterm-plugins-ui`, `nocterm-layout-ui`, `nocterm-vault-ui`, `nocterm-keymap-ui`,
`nocterm-agent`, `nocterm-agent-settings-ui` and `nocterm-hubs-ui`.

## System plugins and core contributions

A feature crate that owns a sidebar panel or a status bar widget declares it in a `plugin`
module: `pub static PLUGIN: SystemPlugin` for a feature packaged as a system plugin
(snippets, containers, workspaces, monitor, and the required AI agents plugin), or `pub const CORE: &[SystemContribution]`
for a core function (connections and files). Its `register` places the contribution with
`Workspace::register_panel` or `register_widget` under that id and returns
`Result<(), RegistrationError>`; bootstrap reports a refusal and continues. Actions reach a
panel by id (`toggle_panel`, `open_panel`), so nothing outside the workspace holds the panel
entity. The application lists every plugin once in `src/shell_setup.rs`. See
[ADR 0082](../adr/0082-system-plugins-and-core-contributions.md). A toolbar, a strip along one
edge of the tab area, registers the same way with `Workspace::register_toolbar`; the workspace
creates its view only while an edge shows it and draws the top edge under the tabs
([ADR 0153](../adr/0153-toolbars-and-user-plugin-requests-timers-and-terminals.md)).

`nocterm-plugins-ui` owns the Plugins settings page: the plugin list with its chips and, for
the selected plugin, the Enabled switch, the contributions, the settings form and the link to
the page the plugin names (`settings_page`; one link per plugin that names one, nested or
top-level like AI). It reads
the plugin catalog, switches plugins through the `PluginToggles` port named for that need
(the application implements it over `[plugins]`) and draws the settings of a plugin from
the `PluginSettingsDirectory` it is given. It keeps no storage and knows no plugin by name.
The application registers the page as a lazy guest page, and registers the pages that
plugins keep (Monitor, Workspaces) nested under it with `SettingsPageRegistration::under`:
they are not navigation entries, the Plugins entry is highlighted while one is shown and a
back link returns to the plugin's row. `nocterm-settings-ui` refuses a missing or nested
parent. `OpenPlugins` and `OpenPluginPage` open the page and a plugin's page
([ADR 0086](../adr/0086-plugin-enablement-and-the-plugins-page.md)). The detail of a plugin with
contributions also links to the editor with its first item selected.

The page also holds the User section (`UserPluginsSection`). It states whether this run loaded the user plugins
(`UserSession::{Loaded, Held(HeldBy)}`, with `HeldBy::{SafeMode, NotAllowed}`), shows the "Allow
user plugins" switch, which stores the choice for the next start through the narrow
`UserPluginsSwitch` port, and, in a loaded run, the list, detail, removal questions and audit log
through the `UserPlugins` port. The header's Add plugin action opens a modal for package selection
and consent; folder discovery starts only while that modal is open. Closing it invalidates any
late result, and reopening coalesces into one fresh listing after an in-flight folder operation
settles. A held run shows the reason,
allows opening the plugin folder, but offers no install or list. The application implements both
ports; the section keeps no storage
([ADR 0093](../adr/0093-user-plugins-start-off-and-the-api-stays-compatible.md)).

`nocterm-layout-ui` owns the editor of the status bar and the panels, one section of Appearance
(`layout_section`): the layout shown, the selected item, undo and redo, rename and delete
confirmation, and the one-line preview of the bar, which is where the layout is edited. The
whole preview and the tray take drops, and no drop over them is refused: where one over the
preview lands follows the pointer against the entries painted last (the half of an entry it is
over, the members of a group for a panel, the nearest zone away from every entry), and one
accent mark shows it while the item is held (a drop names a place; the move itself is a rule of
`nocterm-window-layout`). Every chip, pill and separator has a menu, built when it opens, and the
keys act on the selected chip. It writes every change as one checked update of `[layouts]`
through `nocterm_workspace::edit_layouts`, which applies the pure rules of
`nocterm-window-layout`, and shows the result of the write. It reads the plugin catalog and
enablement, draws no plugin settings (a chip's menu opens the plugin on the Plugins page), shows
what the host knows of a user plugin in the chip's tooltip through `UserPluginFacts`, and holds
no layout rule. The application places the section in the ordinary Appearance page with
`SettingsPageSpec::with_sections` from `src/shell_setup/layout_editor.rs`, and
`OpenLayoutSettings { select }` opens it with an item selected
([ADR 0087](../adr/0087-status-bar-and-panels-editor.md),
[ADR 0094](../adr/0094-panels-stand-alone-and-the-bar-preview-is-the-editor.md)).

## Terminal

A visible terminal requests graphics through its installation's bounded worker
pool. It clips each projected span against the grid, keeps frames by source
allocation identity and drops unused atlas entries. Animation invalidates
paint at the nearest visible deadline
([ADR 0185](../adr/0185-terminal-inline-graphics.md)).

`CredentialCapture` owns one immutable `CredentialOriginGuard` and connection
options. New terminals capture once; reconnect and observations preserve owner
identity. A program tab inherits its host's `SessionSource`, with a fail-closed
credential store, instead of consulting another window's factory. Native ports
retain the original source; account equality in AI workspace capabilities applies
to program tabs as well. A program whose host has no session stays ThisComputer.

`nocterm-terminal` owns the terminal model/view and observes session
and typed terminal settings changes (unrelated published settings revisions do not reapply emulator options). Private model owners separate session/prompt lifecycle,
transport input and live leases, screen/search presentation, credential candidates
and output recording. The view keeps independent frame-cache, keyboard/composition,
cursor-clock and pointer owners. Selection and scrolling use named model actions;
consumers only receive immutable emulator and painted-frame projections. See [ADR 0038](../adr/0038-private-terminal-state-owners.md).
The input owner holds a bounded order of pending clipboard reads and later user
input for the same connection. Program replies proceed independently. Prompt
and connection transitions cancel pending clipboard input
([ADR 0174](../adr/0174-terminal-paste-waits-without-blocking-the-window.md)).
`open_attached` opens a tab on an `AttachedSession`, a session reached through its own transport
(no feature uses it at present):
`Event::Restore` repaints a fresh emulator without recording the picture, a repeated `Connected`
of the same session starts no second automatic recording, and closing the tab detaches
([ADR 0095](../adr/0095-attached-sessions-restore-and-detach.md)). Its renderer decorates otherwise unstyled default-color
output with semantic roles for timestamps, validated IP addresses, versions,
process/user identifiers and important messages. ANSI colors and program styles,
selection, search results and block cursors take precedence. This presentation
never enters clipboard text, recordings or terminal transport. A per-view cache
uses the emulator's paint generation, viewport size, scroll offset and screen
identity. Protocol traffic updates input state and sends replies independently of
screen invalidation. Recording publishes file path and error changes separately
from the grid, while the append handle exposes physical write progress. Scrolls
reuse decorated logical lines that overlap the previous viewport, identified by
their absolute grid row and visible wrap boundaries. Blink and selection repaint
reuse roles, and palette colors resolve at paint time.
Only visible rows are examined, joining soft wraps on either screen. Matches
touching a clipped soft-wrap boundary are skipped without reading off-screen
text; complete fields elsewhere in that visible group still receive decoration. Work is
bounded to 64 KiB of text and 65536 examined cells per frame, 4 KiB per logical
group, 512 field matches per group and 4096 retained compact spans. Oversized
groups are left undecorated. The overlap cache holds at most 512 visible groups.
After output changes, a group's exact visible text and wrap boundaries can reuse
the recognized roles. The view projects those roles against the current cell
positions and styles. Retained text and byte roles together use up to 128 KiB
per viewport. The cache drops groups that leave the viewport and clears on resize
or screen switch. Disabling `terminal.semantic_highlighting` releases the cache
and skips parsing. The Terminal settings switch is enabled by default.
Theme ANSI colors are used only when their normal or bright variant meets 4.5:1
contrast against the terminal background, otherwise the original foreground is
kept. Built-in field captures follow the bounded line decoration approach used
by [iTerm2 triggers](https://iterm2.com/triggers.html) and the semantic log fields
in [lnav formats](https://docs.lnav.org/en/latest/formats.html).

The pointer owns selection and accumulates fractional lines for edge scrolling
on GPUI's window frame clock. The edge speed depends on pointer position and
elapsed time. Releasing, changing input ownership or reaching a scroll boundary
ends the frame loop. Dragging within the same selection endpoint asks for no
new terminal snapshot.

Typed session options inherit global TERM, charset, proxy and output-recording
defaults, with explicit profile/quick-connect overrides. A shared options form in
`nocterm-ui` keeps settings and connection features independent. Terminal owns
text-boundary admission and uses VT’s shared incremental codec and bounded shell
observer. Combining marks retain the base cell style. OSC 52 clipboard writes are denied by default; opt-in requires
the actual screen to have focus in the active window. Clipboard reads remain
denied. Terminal replies and mouse
protocol bytes bypass conversion. Its output recorder uses a bounded worker,
private capped files, visible failures and an application-quit drain. Neither
authentication answers nor the input stream enter the recorder.

Session Settings reuses the validated session options editor for transient
overrides. Safe reconnect retires the previous session, event pump, prompts and
remote filesystem before starting a new epoch. Credential association failures
retain their original owned concrete cause. A failed history link leaves the
authenticated credential saved; late completions cannot replace a newer prompt.

Terminal input preserves typed charset failures and distinct command, snippet,
live ownership and queue refusals through the workspace seam. Explorer path drops
use a private `FileDropError`; validation precedes one native paste submission.
Agent observation retains terminal causes during asynchronous work until its tool
result. Snippet execution retains target selection and typed failures until the
notice, and never retries a paste after submission if focusing its tab fails.

Terminal implements separate workspace state, text, input, live command, execution,
user sign-in, reconnect and snippet-paste ports through weak Item/model handles.
Agent approvals capture the original session at intake; reusable grants expire on
epoch changes. Reconnect waiters hold their accepted receipt and cannot follow a
later replacement. User card callbacks retain the original prompt token and input;
identical-looking replacement prompts receive a fresh empty field. Background opening
checks live chat, registration and attachment authority before creating a session.
Its private owner captures the original receipt through workspace independently of
chat lifetime; failed handoff closes only that same still-background session, preserving
replacement connections and tabs the user promoted.

## Terminal keyboard input

The view forwards repeat and release events only for accepted terminal input,
tracking at most 128 held keys. Deferred text acquires physical ownership only
when its commit succeeds. Application bindings, platform keys, focus changes,
composition, reconnects and negotiation changes discard stale ownership; key
release does not scroll or clear selection. GPUI text preference leaves AltGr
and dead-key composition to the input method without duplicating characters.
Text-only commits use kitty's unknown key 0 when report-all is requested, with
Unicode text codepoints only when associated-text reporting is enabled. GPUI
supplies logical keys and produced text, but no reliable physical base-layout
key, keypad identity, modifier handedness or lock state. These are never guessed:
known shifted values can be reported, generic modifier names are ignored, and
optional alternate identities are supported by the VT API for hosts that have
them. Platform-key combinations remain application shortcuts.

## Connections, settings and Explorer

`nocterm-connections` owns the grouped sidebar, profile editor, editor inputs,
session-intent conversion and quick-connect menu. `Connections` aliases the actual
`nocterm-connections-store::ConnectionStore` service entity. Pure document formats
and checked transitions belong to `nocterm-connections-model`; the app supplies
preloaded documents and repository writers. Editor, reload and quick-connect
use injected identifiers/defaults retained by `Installed`; recent-use intents
receive their timestamp from the service's injected clock. `Installed` retains the
actual `FactsService` entity. `FactsPresentation` projects immutable flag bytes to
one cached thumbnail per country, with embedded fallback after a terminal negative
result. The largest side of a flag raster is capped at 128 device pixels.
Raw fact persistence, detection admission and native job reservations
belong to the GPUI-only service. `ObservationDeps` arrives explicitly from bootstrap;
no view performs native acquisition. Weak rotating source projections supply original
Item/session receipts and retry refused work by re-reading live capabilities after
capacity events, without retaining a waiting request/FS payload. Workspace event bursts share a deferred projection, retaining their admission opportunities until the sources settle. `FactsPresentation`
shares generated system icons between the sidebar, editor and connection summaries.
The last reference to a source releases its decoded raster and atlas entries.
Icons and flags reach other features as renderable metadata in `ConnectionSummary`.
The Agent attachment menu requests system icons and flags within its visible scroll region.
`TabBar` supplies the main bar's foreground opener and the lazy Tabs settings
page. It resolves the active terminal's captured session, the latest saved or
quick connection, a local shell, or an account-bound saved profile. The profile
picker shares the Jump Hosts list presentation and refreshes on committed edits
([ADR 0186](../adr/0186-main-tab-bar-session-opening.md)).

The empty workspace projects its six most recent saved profiles through
`ConnectionDirectory`, using current names and the same icon and country policy as
the sidebar. Quick destinations and deleted profiles are excluded. Selecting a
recent server defers opening through the normal authentication path until the
workspace borrow ends. Editor sections own their address/metadata, authentication, jump hosts, launch and appearance
controls and subscriptions. They project one pure domain draft, with a scrollable
active form, separate multiline notes and AI description, and fixed footer;
typed validation selects the section containing the invalid field. The Jump Hosts
section edits the ordered route from saved connections or `user@host[:port]`
addresses and reports an unresolvable route when saving. Opening a connection
resolves its route from the current profiles in the connections feature, posts a
notice when it cannot, and hands only resolved hops to the session spec. The
terminal labels hop prompts with the hop's address, selects a saved credential only
for the hop it belongs to and never remembers answers to hop prompts
([ADR 0060](../adr/0060-ssh-jump-host-routes.md)). Deleting a connection that has jump
hosts removes its recents rather than leaving plain destinations that skip the route. Folder membership
changes persist a complete profile before publishing new state; explicit folder
names keep empty groups available as drop targets. Group rename, ungroup and
delete are single queued mutations; removed profiles unlink their recents and
vault credentials are left untouched. Profiles use durable checked edits through
`nocterm-store`; recents and detected facts remain optimistic and coalesce. The
injected shutdown coordinator captures profiles/recents together, saves independent
uses before waiting for profile outcomes, and applies only physically successful
prefix/final effects. The service supplies typed publication errors; the domain supplies codecs;
no separate writer loop or quit handler remains. Unknown top-level profile tables
and comments on retained keys round-trip through the existing atomic writer.
`nocterm-settings-ui`
contributes a single settings Item with a page list. The app supplies a checked ordered catalog with
explicit eager/lazy registration and a required default; validation invokes no factories. Each Item
constructs eager pages in order, reuses lazy pages and closes only constructed pages. The host follows
shared document diagnostics and save feedback; independent pages observe their own inputs. The ordinary
and startup catalogs retain separate application policies
([ADR0057](../adr/0057-checked-settings-catalog.md)). Every control saves itself:
switches and choices at once, text when typing pauses, on Enter and on blur.
Invalid text stays in its field with the error and is never written. Feature-owned
bindings retain the actual validators, labels and section identities. Shared UI
`SettingsTextField` owns private native input, debounce and checked receipt state;
its callback validates the actual ordered candidate atomically. Publication failure
preserves the literal and shows its error; the same text can be retried with Enter.
Each distinct close/page-deactivation flush is admitted before field membership is
released, including behind a pending write. FieldPresentation retains the narrow
parent redraw observation with its handle; removal retires both. Changes publish
through the original SettingsHandle only after a successful write. Newer drafts are
not overwritten by older completion or external updates; pristine fields follow
published changes without a feedback write. Persistent writes run through bounded ordered
background queues; profile drafts carry the original snapshot, so another window
cannot silently lose its saved changes. Pages share `nocterm_ui::form` sections and rows
on the terminal's background. Recent snapshots
coalesce separately from connection opening. Native quit draining is bounded
best effort within GPUI's shutdown deadline. UI's `SettingsPage`/`SettingsPageSpec` contract lets the composition
root inject the lazy Vault page without feature-to-feature dependencies; the
Vault page has Overview, Credentials, Security and Options tabs, and switching
tabs, deactivation and closure clear typed master passwords. `nocterm-files`
contributes an Explorer panel (left zone) and a transfers widget (right zone) as core
contributions, placed by their hints (ADR 0083); the panel follows `ActiveSessionChanged`. The remote
half uses home/listing requests; both halves own their navigation, selection and
background tasks in private `LocalPane`/`RemotePane` entities. Local I/O is delegated
to injected session filesystem capabilities. Request tasks are dropped when
superseded, and generations reject stale replies. The local cwd bridge goes
through Workspace's `LocalTerminal` contract, without Files depending on Terminal.

## Explorer

Explorer receives explicit `Deps` through `install` and `register`; application
composition retains `Installed` and supplies it to each workspace. Transfers and
its status widget retain the supplied TransferService port, so Show Transfers also works before
Explorer is opened. The coordinator handles transfer intents and queue snapshots;
pane entities own their views and emit typed intents without mutating siblings.
The workspace's panel visibility gates automatic home discovery, new directory
listings and deferred refreshes. Hidden panes track the current source and
finished transfers. First presentation loads the current source, and reopening
refreshes an affected directory once. Navigation already in progress can finish
while the panel is hidden.
Local home discovery, listing, completion, statistics and mutations run through
`LocalFs`/`LocalMutations` on background executors. `ListingState` exposes the
presentation of navigation through a public query, rather than exposing pane state.
The local pane requests names, kinds and link flags and retains the accepted listing's
native directory and leaf names.
Visible rows derive display names and action paths from that listing, and
actions retain the owned paths when accepted.
The remote pane shares its accepted root listing with recursive statistics.
Display order comes from a compact index, and the walk counts entries in server
order. Descendant listings use the traversal projection described in
[ADR 0175](../adr/0175-remote-walks-skip-link-target-metadata.md).
Configured local program dispatch uses the injected `ProgramOpener`; the local adapter
owns process spawning and child reaping.

Explorer uses the shared `nocterm-ui` directory input and navigation controls;
the workspace creation picker uses the same completion implementation. Read-only
sources are supplied explicitly through the Explorer domain contracts
([ADR 0072](../adr/0072-shared-directory-selection.md)).
Suggestions use a viewport-constrained popup anchored below the input,
flipping above it when needed, so minimum-height split panes retain usable rows.
Tab and Shift+Tab complete directories from one cached listing; Up and Down
cycle the plain-text popup without descending into a single match.
Editing, blur, navigation and session changes invalidate pending generations.
Enter resolves a literal absolute, relative or home path through the existing
browser loader, retaining the draft on failure. With the popup open, successful
navigation preserves editing and synchronizes its absolute path while retaining
the current focus; a second Enter without the popup closes editing. A shared
Workspace `FileDrag`
contract preserves local paths or pinned remote filesystem/host data. Explorer
uses it for transfers; Terminal quotes its literal paths for the receiving shell
and submits one checked native paste without Enter, independently of the source
host. Wrapper programs can carry a typed receiving-shell syntax through
`ProgramSpec`; Container Shell marks its known Bash/sh launch as POSIX, while log
tabs retain unsupported-program handling. No feature depends on its sibling crate.

Explorer context menus snapshot typed local/remote targets. A mutation dialog runs
I/O on the background executor; completion refreshes only a matching navigation
generation and filesystem instance. New metadata/rename/remove/permission methods
on RemoteFs advertise capabilities and default to Unsupported, preserving custom
transports. Unix local operations traverse retained directory descriptors with
no-follow opens; deletion unlinks links and walks real directories. Recursive
deletion has cancellation points and depth/entry limits, without rollback. Windows
uses a safe atomic no-replace move and bounded path-based deletion; reparse-point
and ancestor checks reject existing links but cannot eliminate active ancestor
replacement races. Native Windows execution remains a separate verification step. SFTP
mutations remain path-based: v3 cannot atomically pin identity between LSTAT and
READDIR/SETSTAT/REMOVE, so concurrent server-side path replacement remains a
protocol limitation. Removing a normal symbolic link never traverses its target.

## Snippets

`nocterm-snippets` owns the serialized snippet library, validation and exact profile/group
matching without GUI dependencies. `nocterm-snippets-ui` registers the sidebar before
containers and projects the active profile through workspace contracts. Snippets for
that profile or its group appear first; all remaining snippets occupy a collapsible
section. Group identities are exact connection group names; unavailable bindings
remain visible in the editor and never turn into global snippets. After renaming a
connection group, reattach its snippets to the new name in the editor. The native
GPUI Kit Editor supplies bundled Shell, JSON, Python, YAML and TOML syntax grammars.
Library writes run in one bounded background queue, rebase checked draft/delete
snapshots on the last persisted state, and publish only after an atomic save succeeds.
Invalid library files remain read-only; their shared load diagnostics retain the
original non-Clone error and transparent native cause through core `SharedError`.
Persistence errors appear in the panel and
editor. The Snippet and Attachments pages keep one draft with a fixed footer;
attachments show searchable server folders with independent direct-profile and
whole-group bindings. Copy preserves code verbatim. Run and a row double-click
resolve the exact last-focused visible user terminal, including the bottom shell,
and share a user paste contract separate from agent execution. Successful submission
returns keyboard focus to that same terminal. The terminal applies
its current bracketed-paste mode and session charset, then appends one Enter after
the paste closing marker. It sends the complete sequence atomically and refuses
authentication, disconnected or alternate-screen states. Shell integration is not
required; SSH and local shells use the same terminal path.

The snippets feature returns one cloneable `Installed` over its exact `SnippetsHandle`,
supplied `SettingsHandle` and draft identity capability. Bootstrap retains successful installation and supplies it to
every workspace/action/editor. Separate installations remain independent; no snippet
global or transitive settings lookup selects the save target. Shutdown registration
failure omits this feature rather than publishing an unregistered writer. SnippetDraft
owns the actual name/description/code controls and original checked-save expectation;
AttachmentPicker owns search, folding and section focus. Save completion advances the
expected record only on success and can close only its original focused dialog. The
viewless library lives in `nocterm-snippets-store`; native document and UUID work
are supplied by `nocterm-snippets-io`. See
[ADR0055](../adr/0055-snippet-storage-boundaries.md), which retains the editor authority
and control ownership from [ADR0050](../adr/0050-retained-snippet-installation.md).

## Monitor

`nocterm-monitor-ui` consumes the workspace's dedicated `MonitorSource` projection.
Selected-source queries read only the focused command capability (or the active central terminal), not all tab titles and locations. Full tab snapshots and large pane projections build transient address maps from the native tree; full terminal lists read only bottom placement and each original title. The shell frame reads the single-group identity directly, without projecting all tab IDs. Burst workspace events share one deferred selected-source refresh; settings observation follows the monitor section. The selected inner workspace session takes precedence; missing or unsupported
workspace authority never falls back to the unrelated outer session or local runner.
Ordinary local contexts retain the injected local policy. Cache identity includes
the original surface and checked resource; watch generations reject stale detection
and readings across switches or reconnects. It keeps bounded surface-specific samplers
and subscribes to `nocterm-monitor-service`: status-bar metrics at the slow interval while
details are closed, with details metrics at the fast interval while open. Consumers of the
same captured executor share one raw script using their metric union and fastest cadence.
The last subscriber cancels collection. See
[ADR0138](../adr/0138-shared-captured-monitor-collection.md). It declares a
status widget for the left zone of the bar in its system plugin and supplies its Settings page as a
`SettingsPageSpec`, nested under Plugins. The page keeps whether monitoring runs, the refresh
intervals and the details metrics; the metrics the status bar shows are a field of the plugin's
settings schema and are edited on the Plugins page. Local host execution is an optional `HostExec` supplied at
installation and retained by its model. Container monitoring selects pure
own-cgroup collection through its already scoped executor, with CPU explicitly
relative to one CPU and memory current/optional limit. Host-only readings remain
absent; unobservable limits never become a host memory percentage
([ADR 0077](../adr/0077-selected-workspace-monitoring.md)).

## Workspaces

The Workspaces page edits the default for private AI chat history. Saved and
temporary workspace settings can override it or return to the default. Turning
it off asks for confirmation before deleting private conversations on this device.
Empty workspaces can switch without a prompt. Saving checks again for new chats
([ADR 0187](../adr/0187-empty-workspace-history.md)).
The agent panel receives the effective preference from bootstrap and uses the
shared General history when disabled. Its terminal seat retains the original
surface ([ADR 0182](../adr/0182-workspace-chat-history.md)).

Workspace removal uses a compact native confirmation. Folder and unknown-provider
locations remove metadata only. Docker/Podman locations offer mutually exclusive
Keep (default), Stop and Delete choices with their consequences. Stop/Delete retain
the original unscoped host and terminal epoch, require a live matching capability,
and affect other workspaces sharing that container. Busy controls prevent duplicate
submits and dismissal; errors stay inline. Known completed effects remain visible
when catalog publication fails, and Retry removal publishes metadata only. Images,
volumes, bind-mounted host folders and chat history are retained; Delete loses the
container writable layer. The feature never closes or retargets open surfaces
([ADR 0078](../adr/0078-explicit-workspace-container-removal.md)).

`nocterm-projects` presents the saved workspace library and a branching creation
wizard. Its private navigation owner projects Connection, Project and conditional
Tools steps without duplicating retained input entities or setup mode. Connection
validates only resource selection, Project validates name/directory/repository,
and Tools appears only for new containers. Next and Back do not prepare resources;
final Create retains full validation and the existing preparation/publication
lifecycle. Step changes move focus and Back preserves drafts. The body fits normal
720p windows; only small windows use body scrolling, with actions fixed outside.
Direct
connection uses the shared directory picker when the captured source exposes a
filesystem. Existing container selection combines independently acquired Docker
and Podman results; creation selects the engine, image and supported tools.
The form retains its original host authority while another tab is selected.
Without a selected server, an injected local executor enables all three modes on
This computer without opening a terminal. Active remote workspaces and selected
disconnected or stale remote terminals refuse creation instead of falling back to
local capabilities. Container rows preserve full engine/ID selection independently
of truncated names, image labels and status summaries.
An independent `ContainerPicker` owns captured inventory discovery, filtering and
exact selection. Discovery starts when the Connection step shows Existing
container or the Custom image's Local images tab. Its task is canceled when
neither view needs it or the dialog closes. A completed discovery is shared by
both views for the lifetime of the wizard, with explicit Refresh in Existing
container. Search matches names, full IDs, images and engine without I/O or
changing a filtered-out selection. A successful host discovery prepares the image
index once. The container picker lays out only rows near the scroll viewport.
The local image picker shares the discovered snapshot and retains up to 25
matches for its current query. The fixed shared header retains the original
server. Image sources use a single full-width bounded result viewport.

A connected General terminal's context menu creates a temporary folder workspace
from that exact terminal's observed working directory and captured launch, even
if another tab is selected. The tab context menu and header gear open the same
workspace settings. Clicking a known folder in the header edits it in place.
For host folders, Tab completes the path with the shared directory input.
An unchanged root lists its children. The editor captures the local reader or a
matching live remote filesystem from its own surface or original parent.
Container paths stay literal and never use the host filesystem.
With suggestions visible, Enter accepts the highlighted folder and keeps
the editor focused. Tab then lists children. With the list closed, Enter
applies the folder to the definition captured on click, removing the
completion separator except at the root. Escape or focus loss discards the draft.

Workspace settings use the connection editor’s left navigation with General,
AI and Environment sections. The form retains a single draft and one Save
action across sections. The environment is captured at open and inspected on
first visit. The editor keeps its position while the backdrop fades in, so
GPUI can reuse its content between notifications. The creation wizard retains
its step navigation.

The shared path input also wraps native fields in settings and connection
forms. Arrow keys move the highlight without publishing intermediate choices.
Local program and key paths include files. Remote completion requires a
matching live session and never falls back to the local filesystem.
Same-host folder edits change the root for future terminals, not existing shells;
temporary definitions live only in the current application process
([ADR 0179](../adr/0179-temporary-workspaces-from-terminal-tabs.md)).

Projects retains Workspace for outer ProjectView admission, Panel/action
registration, focused source capture, General Item enumeration and connection
directory projections. Its ProjectTerminal contracts and context errors are
imported directly from workspace-ports; container Engine/Image/Container remain
domain DTOs ([ADR0079](../adr/0079-project-terminal-contracts-below-shell.md)).

Projects retains its supplied `SettingsHandle` and provides the lazy Workspaces
settings page. Shared checked text receipts edit the domain-owned
`WorkspacesSettings` section. A creation window snapshots the container directory
default and resolves empty Attach/Create paths to it; saved locations and existing
drafts are unchanged by later setting publications.

Independent ImagePicker and LanguageChooser entities own image and version drafts.
Immediate local filtering shares no failure state with debounced registry search.
Search retains the source and engine, invalidates obsolete generations and uses a
bounded 16-entry, 90-second cache; recognizable rate limits impose a 60-second
cooldown without automatic retry. Complete manual references remain usable.
Language rows preserve custom version drafts across enablement, render the Rust
mark with theme foreground and project checked selections into preparation. The
shared chooser also serves explicit existing-environment tool changes. Custom
images are checked against their actual platform before installation. Image and
inventory lists have their own bounds within the relevant step
([ADR 0074](../adr/0074-captured-host-image-search-and-language-versions.md)).

Workspace settings retains exact original surface/session authority and separately
projects observed environment facts, installed versions and tool-change status.
Metadata Save does not install languages. Disconnected remote targets remain
descriptive until ordinary connection recovery; a scoped executor is never treated
as an original host executor. Library rows show the server caption without an OS
icon and project a compact Docker/Podman badge from the checked locator. The whole row
uses the Containers hover treatment; settings and removal actions appear only
while that row is hovered. Footer progress
shows observed layer bytes or an indeterminate phase, independently of action labels
([ADR 0075](../adr/0075-observed-workspace-environment-management.md)).

Preparation is separate from durable catalog publication. The view presents
progress and typed failures without owning process execution or a second writer.
Saved locations resolve through an explicitly supplied provider registry; an
unknown provider keeps its workspace and history but cannot acquire a terminal.
Container locations expose no host filesystem fallback. Inner terminals retain
the normal terminal lifecycle and their original workspace surface
([ADR 0071](../adr/0071-provider-workspace-locations.md)).

## Containers

`nocterm-containers-ui` lists the active host's containers in a sidebar panel
whose switcher shows the running count. Its model follows the active host and
reads that host's shared `HostContainers` from `nocterm-containers-service`, so
every window on one host connection shares one watch
([ADR 0131](../adr/0131-one-container-watch-per-host-connection.md)). A container's log and a shell inside it are `ProgramSpec`s opened
through `Workspace::open_program`; the terminal runs them with
`ProgramTransport` over `HostExec::terminal`, so no feature opens a
connection of its own and the tab follows as the same host.
The panel prepares ordered rows when the host model or a fold changes. The list
measures and paints only its viewport and overdraw, retaining the top row by
identity where possible.
Destructive confirmation captures the host executor, engine, object IDs and
connection epoch when the dialog opens. Switching hosts or reconnecting
invalidates that confirmation; completion asks only its original context's watch to
relist what the action changed. Its optional local executor and the shared
`ContainerHosts` come from the `install`ed handle at registration; another window
cannot replace them through workspace service lookup.

## Vault

The vault feature receives `Deps::new(Arc<dyn VaultAccess>)`; `install`
returns an owned `Installed` handle retained by the composition root and reused
by every window. Settings page factories and action handlers capture that handle,
so views and credential bridges do not read a vault global or import adapters.
Installation retains the supplied settings service as well as the vault service
and its published-policy subscription. Auto-lock changes read that exact published
owner; page factories and the startup prompt retain the same authority. Each view
owns its cancellable status subscription. The feature handles
`workspace::UnlockVault` and `workspace::LockVault`
application-wide, so the palette and a terminal's sign-in prompt can unlock the
vault in a small dialog without opening Settings and without depending on the
vault feature. The credential list describes a private key by its fingerprint, never its
secret. An explicit eye button can reveal one password or key passphrase through the vault's
separate management read. Hiding it, leaving the tab or page, refreshing or locking drops the
zeroizing secret and cancels the pending delivery; a changed vault status revision also fences
late results.

The Credentials tab owns the most recent credential metadata and prepares name
and server search terms when the service supplies a list. It uses a bounded
Settings viewport ([ADR 0166](../adr/0166-settings-pages-can-own-a-bounded-scroll-viewport.md))
to build rows near the scroll position. Search and actions operate on the
current records, with edits addressed by credential ID. Closing the page or
locking the vault clears the metadata, search terms, and drafts.

In a hub window the connection editor also shows Agent access of a saved server, through the
`ServerAgentAccess` port the application supplies with `EditorInputs::with_agent_access`; the
switch acts at once, and a refusal is shown under it. Without an open session it first opens
the connection without a tab through the workspace's session factory (the sidebar's path, with
the saved credentials), shows it in its tab if it asks the user to sign in, waits for the port
to report the session, and closes it afterwards unless shown. The sidebar rows of that window
show the port's state of each server and re-render on its `observe`
([ADR 0148](../adr/0148-hub-chats-run-on-the-hub-and-use-the-agent-chat-ui.md),
[ADR 0149](../adr/0149-agent-access-connects-with-saved-credentials-and-profiles-have-one-space.md)).
The connection editor chooses, creates and imports a vault key through the injected
`VaultSshKeys` port (`EditorInputs::with_keys`); the terminal answers a private-key request
only from the credential store and waits for the vault to unlock. See
[ADR 0102](../adr/0102-ssh-keys-are-kept-in-the-vault.md). A password typed in the editor is
kept through the injected `SavedPasswords` port (`EditorInputs::with_passwords`, implemented
in `src/vault_passwords.rs` over the window's vault) before the profile is saved, and the
profile names the record; its `VaultPlace` says whether that is this computer's vault or the
account's, which also decides whether *Key file* is offered and whether a prompt keeps its
answer by default ([ADR 0150](../adr/0150-an-accounts-servers-keep-their-secrets-in-its-vault.md)).

## Agent

AI is gated by `Settings.ai.enabled`; switching it off tears down prompts,
permissions, tool registrations, processes and panel visibility across windows.
Chats are saved one file each in a private state directory and reopened through
the agent's session resume/load; fork uses `session/fork`. All three are sent only when
advertised. Favorites have a separate state file. Usage limits come only from
agent `usage_update` metadata, interpreted as each agent's profile says. The card
shows an unavailable hint until the agent reports limits and never initiates
provider requests or reads provider session files. See [AI agents](../AI_AGENTS.md) for protocol, limits and
privacy boundaries. On Linux, `nocterm_ai::sandbox` validates supplied path facts
and derives the ordered mount policy; the ACP adapter resolves native paths and
launches bubblewrap. Startup uses the injected `WorkdirResolver` to prepare the
canonical directory shared by the process and session. Fresh launch validation
rejects changed or protected directories and unavailable bubblewrap without an
unisolated fallback. A changed isolation setting restarts running agents.

The AI agents settings page lives in `nocterm-agent-settings-ui`. Composition gives it
the `SettingsHandle`, the installation's `AgentsHandle`, the `SandboxProbe` and an
optional local `DirectoryRead` for executable and working directory completion. It
edits the `ai` section only through AI's validation rules. It reports availability while keeping the isolation controls visible; launch
checks availability again rather than trusting the displayed result.

The agent attachment picker presents a permanent local-shell choice followed by
ad-hoc sessions and unique saved profiles. Profile identity, rather than display
name or tab count, determines uniqueness. Original surface receipts still govern
local creation and background-session presentation. The title menu captures its
original chat; MenuView retains at most one cancellable clipboard operation and
formats an admitted immutable snapshot through the pure AI conversation exporter.

A chat's input — the draft, the attachments and images for the next prompt
and the queue of prompts waiting to be sent — is its `Composer`, kept apart
from the conversation and the session ([ADR 0009](../adr/0009-thread-composer.md)).
Its state is private. Prompt admission prepares a candidate queue, validates structural
and storage budgets without mutation, then commits the queue, draft and image changes
as one transition. Editing retains the original context until the edit ends.
The native input owns atomic image tokens. Its per-document identities keep
pictures in reading order through typing, selection and undo. Deleted pictures
can occupy one additional prompt budget until the input is replaced
([ADR 0184](../adr/0184-inline-images-follow-prompt-order.md)).

A private `SessionDriver` owns the lease, session phase, visibility, pending restore,
reported agent information and outstanding-operation counter. Open, authentication,
prompt and cancellation operations return their captured ticket, connection, session
and registration authority to named coordinator actions. Late completion cannot
mutate a replacement session; an undelivered open closes its original agent session.
Holding work remains visible until its original guard ends, including after lease release.

A private `ToolRuntime` owns approval admission, fixed turn context, structured command
jobs, live observations, terminal handoffs and tool-display state. Its nested owners
return snapshots and named effects rather than mutable state. Fixed prompt attachments
do not follow later composer defaults. Jobs retain their original executor identity;
cancellation preserves bounded readable outcomes. Terminal sign-in waits retain their
prompt epoch, reconnect cleanup retains its original receipt, and background cleanup
preserves terminals promoted into ordinary tabs. A human sign-in wait does not spend
the connection deadline: each stretch of machine work has a 60-second budget, and
prompt polling uses a slower cadence ([ADR 0181](../adr/0181-sign-in-waits-do-not-spend-connection-deadlines.md)). Existing document, configuration,
composer and archive owners remain separate from these responsibilities.

A private reconnect dispatch owner moves accepted calls and their original busy
operation guards into a receipt-scoped sequence. Each waiter keeps its own timing;
readiness cannot overtake an earlier joined call. One ready head is consumed at a
time, with original session, registration, workspace and live window checked again
immediately before dispatch. Cancellation drains responders through recorded tool
completion. Ordering ends at synchronous launch rather than process completion.
This covers calls that joined the same accepted reconnect receipt; later directly
admitted calls after connection retain their existing behavior. No new acceptance
cap or absolute pending-memory bound is imposed.

`ThreadNotice` owns status text and failure emphasis, while `ThreadBindings` retains
the originating window and subscription lifetimes. Four `AgentThread` coordinator
files route lifecycle, incoming events/completions, durable input/history actions
and outgoing dispatch. Finite operations own captured request authority, timing
and delivery state; weak chat updates invoke named probes or completions rather
than leaf algorithms. Turn context consumes supplied workspace observations;
native terminal dispatch uses the original accepted capability and session.
See [ADR 0044](../adr/0044-private-thread-coordination.md).

A private `ChatConfig` owns per-chat desired choices, reported options and modes,
slash commands and their revision, prompt model labels and bounded pre-open controls.
It accepts asynchronous replies only for its current session ticket. Opening reports
retain desired choices until reconciliation finishes; each available choice is tried
once per ticket and reevaluated after dependent option replies. Only matching-session
pre-open controls are applied. The coordinator in `session.rs` performs requests and
persistence effects, saving accepted choices before dispatch. Configuration is separate
from the transcript reducer, and restart snapshots retain preview data while excluding
pending controls and attempts ([ADR 0034](../adr/0034-chat-config-composer-owners.md)).

A private `ChatDocument` owns identity, metadata, transcript, semantic revisions,
publication diagnostics and cached persistence budgets. Composer and configuration
remain separate owners. Accepted durable row or metadata transitions advance the
revision before timestamping; snapshots, clean browsing and capture do not. A revision
records accepted activity, so changing a saved value and changing it back can remain
dirty. Matching updates and view-only plan, usage or token changes remain clean.

The document compares affected saved rows before mutation. Only the codec's bounded
transcript window is durable; normalization supplies concrete patches to the existing
tool-display metadata key. Literal drafts and queued payloads share their immutable
storage while metadata projections retain no second transcript/media baseline.
Snapshot framing uses the existing identity and timestamp. The transcript reducer
receives timestamps from its coordinator. Each panel
and chat retains explicit host collaborators through ChatHost, including a
ChatMetadataSource injected by root and shared by all windows. New/fork identities
and timestamps are supplied to pure document transitions; version-one
protocol-backed history retains its current representation
([ADR0040](../adr/0040-native-chat-metadata.md)).

Deferred normal offers coalesce while preserving an immutable candidate and its
semantic revision. Capture offers pending work without consuming it. Admission to
the shared writer and physical publication have distinct acknowledgements; retry
retains the same revision/snapshot, and old failures cannot pause newer desired work.
Normal panel removal captures before releasing the document, retaining the owner when
admission fails. Archive hydration applies an already accepted draft overlay with its
original revision and timestamp; eviction requires settled durable state.

Disabled presentation is released only after the current immutable candidate is
admitted or the document is settled; rejected admission retains its input. Physical
failure still retries that original admitted snapshot. Normal archive eviction
keeps its stricter settled-state gate. See [ADR0037](../adr/0037-chat-document-semantic-revisions.md).

Archived chat hydration belongs to a private feature `Archive` owner
([ADR0031](../adr/0031-archive-hydration-owner.md)). It queues typed open, fork,
rename and pin intentions and accepts a result only for its local load generation
and the coordinator's current session/document ownership. Literal draft edits
replace the saved draft and timestamp together. The runtime loading permit remains
held through hydration and resident trimming; the panel releases it through a
named command. Untouched archives yield no quit snapshot, while edited archives
yield a draft-only patch through the shared storage service.

Provider permissions and terminal bridge approvals belong to a chat's private
`ApprovalInbox`. Its provider queue owns each responder until one valid choice
or cancellation; automatic provider policy selects only an unambiguous `AllowOnce`
option and never grants terminal authority. Provider and bridge cards share a
monotonic token sequence, preserved when queues drain. Panel cards carry immutable
projections and dispatch to the original weak chat owner and token, so stale actions
cannot approve a different queue entry or a different chat.

The coordinator supplies fresh session and registration gates for each transition,
records bridge activity before its response or execution, and retains terminal
resolution, executor identity and live-command lease checks. Terminal grants are
cleared on attachment removal and session release; unsafe live input always needs
an explicit choice. Session release cancels queued approvals while retaining the
conversation and document-owned execution resources.

Configured local Explorer editors use the injected `ProgramOpener`; feature code
performs no native process spawn or wait. Launch errors use an App-owned task and
remain scoped to the original window even after the pane is removed. Configured
remote editors retain the host-session route. Default-application/file-manager
operations continue through GPUI's platform open/reveal surface.

Explorer refreshes the affected destination after a finished transfer that acknowledged a
file publication or destination directory preparation, including transfers that later fail
or cancel. Empty-directory copies therefore refresh without being counted as completed files.

Agent presentation receives immutable `Installed`: the actual RuntimeHandle, image
capabilities, shared layout/settings handles, metadata, optional terminal auth and, with
hubs, the hub agents service. Private feature owners retain
the actual controls and their subscriptions/tasks: MessageList, ComposerView,
HistoryColumn, PanelLayout and MenuView. Original chat/input/search/catalog/list
identities guard deferred completion. Transcript rows borrow the chat's `AgentThread` into
the same `EntryRenderer`, preserving original producer activity. A hub agent's chat is an
ordinary agent chat over the hub connector, so its transcript, composer, approvals, model
choice and history use the same owners as a local chat; its servers are configuration flags
(`ConfigCategory::Server`) that the attach menu and the composer's chips show in place of
terminals for an agent with tools of its own; the new-chat menu of a hub window adds
that hub's agents (`AvailableAgents::offered_in`), the window of this computer offers none,
and a `ChatsChanged` event of the hub reloads the history. A run started from another device
shows as a neutral turn notice and keeps the composer waiting until it ends
([ADR 0148](../adr/0148-hub-chats-run-on-the-hub-and-use-the-agent-chat-ui.md)).
MessageList reuses one ImagePipeline for
preview cache generations and remeasures rows only for accepted delivery. Its 32-entry,
64 MiB preview cache reserves each identity with a weak reference to the source allocation.
Loading accounts for the bytes held by the task and reserves bounded display output.
Ready entries retain their display pixels and the small allocation identity. When a pending
decode is using the space needed by another, admission waits for completion before evicting
a ready preview. One installation shares four physical image slots across attachments, queue edits
and previews. Waiting selections and queue edits receive newly available slots before
queued previews. At most four new selections wait per installation, with one preparation
per composer. Closing or switching composers cancels their pending preparation. An active
decoder retains its slot until the physical work finishes.
Preview jobs move native RGBA8 pixels into a GPUI frame after converting them to
BGRA in place. Encoded projections still use the bounded PNG decoder. The preview
cache owns the render image and releases its atlas entry after its last preview is
evicted or on clear. Workers reuse an image with the same dimensions and BGRA bytes.
The composer, queue and transcript reuse a preview when they share the same encoded
image allocation. Raw source bytes are charged during composer preview work. A loading
preview records which chat regions are waiting. On delivery only standalone
agent images require row remeasurement. Sent user images use the same fixed-height
chip and hover preview as the composer, inline with the surrounding selectable text.
Preparation guards apply immediately. Only after 180 ms does the attachment button
show progress and the send button dim, without inserting a footer row. Preview delivery refreshes
the regions that requested it, that must retry after the loading limit clears, or that may
still display an evicted preview.
Counts and remaining bytes are admitted before file acquisition or base64/decoder allocation.
When inspection supplies decoded pixels for the final file of a selection or a single
pasted image, the composer admits the originals first and transfers that decoder result
with its existing work permit to the preview task. The source lives only for in-flight work
([ADR 0177](../adr/0177-attachment-batches-reuse-one-inspection-decode.md)).
Image chips borrow the admitted preview through a weak handle and fit the
tooltip to the viewport. The transcript overlays navigation without reserving
text width. Its menu validates the chat binding and transcript generation.
User and response anchors update as rows change. Link previews and copy
targets use the rendered Markdown hit without fetching the URL. Copy
feedback expires on a single cancellable timer per list.

Literal tool input and output keep their scroll offset in GPUI's keyed element state.
Their axis masks consume wheel input before the transcript's mask; vertical input
chains to the transcript at a text boundary or when the text fits, and horizontal
input stays in the text viewport. MessageList keeps
each agent message's and expanded reasoning's parsed Markdown per row, so a row
scrolled back into view keeps its parse. The chat document's transcript generation
marks replacements. Within one generation, stream updates and reveal ticks let the
row sanitize and parse just the appended text, unless an image marker crosses the
chunk boundary. PanelLayout keeps separate views for the transcript, history,
approvals, status and footer (queue, commands and composer). The approval and
footer regions are cached to their content and retain their last
height while reused. The status stays live so its layout-time animation wake is
not discarded by content-sized replay. The thinking indicator paints three
time-based rounded quads; its paced redraw invalidates only the status region,
without rebuilding the composer or its attachment index. Any panel notify
redraws every region; a change of the open
chat redraws the transcript only when its rows or what they show changed, typing
redraws the footer, and the coalesced redraw of other chats redraws the history only
when a listed row changed. The history view retains filtered chat order and a
GPUI virtual list. Scrolling builds the rows in view, while the search field and
side selector stay in place. The viewport keeps a focused rename field alive and
anchors scrolled history to the same chat across reorderings. Transcript selection
uses the shared window frame loop for edge scrolling in its ancestor viewport.
Attachment
preparation preserves chat/lifecycle/composer revision checks and admits a complete
validated candidate collection atomically. The feature never decodes image data. Live ACP transcript admission checks its 20,000-row
and 64 MiB resident budgets before mutation, including mixed text/tool/control updates.
See [ADR0142](../adr/0142-live-transcript-and-image-admission.md).
Panel coordination retains fourteen private fields.
ChatList binds selection and per-chat observation to the original entity; removal
commits only after existing document admission. SignInCards retains original-token
secret inputs, PanelBindings installation lifetimes, and PanelNotices the actual
cancellable 33-ms redraw task and approval fingerprint. Stateless renderers consume
immutable projections; finite preview/image operations return typed results to named
completions. See [ADR 0049](../adr/0049-bounded-panel-coordination.md).

The connections service schedules injected `RemoteOsDetector` work and owns
probe admission, once-per-session decisions and publication/completion authority.
The feature projects original session receipts and presents checked identities
with its OS glyph/color catalog and manual-icon precedence. Release parsing and
remote read/close work belong to domain rules and the native adapter.
See [ADR 0048](../adr/0048-guarded-connection-facts.md).

Terminal models retain immutable `Installed` dependencies: remote transport,
optional local-session factory, supplied default shell, optional credential
provider and recording registry, and the actual `UiReady` settings handle.
`install` requires complete providers; `register` installs a private factory in
each workspace. Reconnects, background tabs and isolated command tabs use their
original installation. Missing local providers produce the existing unavailable
session result; explicit command and program transports take precedence. Model
and view subscriptions observe published settings through weak entity handles,
without discovering a settings or transport global. See [ADR 0042](../adr/0042-terminal-installed-dependencies.md).


Connection views now receive a retained `Installed` handle with their exact
profile/facts entities, editor inputs, explicit settings and observer lifetimes.
Directories, editors, menus and group actions capture those owners; connection
and facts globals are removed. Session intents remain feature conversions over
the unchanged workspace session factory. Country policy uses the supplied
SettingsHandle. Both profile/recent and raw-fact publication belong to the supplied
service entities. Feature state owns image presentation and original Item/session
source projections; admission/completion authority is checked by the service.
See [ADR0043](../adr/0043-retained-connections-installation.md).

`TerminalCapabilities` provides optional `ConnectionFactSession` alongside its other
narrow consumer ports. The terminal's existing weak Access owner reads one actual
session/ExpectedSession snapshot. Connection source authority compares captured epoch,
full target and original FS directly through this receipt, independent of window
membership/cursor lifetime. Closing the original Item calls its normal disconnect
transition; promoting/transferring the same live Item keeps authority. Unsupported
Items expose no port; no broad Item/ItemHandle/TerminalState API was expanded. The
shared workspace test-support SessionProbe supplies the same receipt and named
close/connection/epoch transitions; its mutable state remains private.

Connection projection callbacks keep weak connection/facts handles and upgrade them
only at execution; App-deferred work does not retain Installed through teardown.
Editor country-input subscriptions capture the narrow weak raw-facts service rather
than the installation, preserving owner-owned subscription cleanup without nested
unsubscribe during callback destruction. UI owners retain the installation itself.


The keymap page receives its actual KeymapHandle from the root's lazy page factory.
It retains the current revision's search terms and matching row indices. Its search
and column headings stay above the virtualized table inside a page-owned viewport.
Its private search, recording and per-view message remain window-local; a retained
weak observation subscription refreshes shared desired bindings and typed native
save errors across windows. Deactivating a page releases interception; closing also releases
observation. It edits only through named handle operations, without a global owner
or mutable model projection. New windows reuse the root installation rather than
reloading the file. See [ADR0051](../adr/0051-retained-keymap-installation.md).
Agent panels and threads retain one `Installed` through their original weak-workspace
ChatHost. Runtime commands, deferred preferences/usage and terminal authentication
use that same installation, while policy is read from its supplied SettingsHandle
at the existing admission/completion boundary. The installation builds one
`AgentsHandle` from the supplied catalog; it registers the AI schema before agents
are resolved. Installation retains a weak-runtime settings subscription;
per-window subscriptions retain weak views and original window handles. There is
no runtime/auth or shared-UI AI policy compatibility lookup. Shutdown registration
status remains separately typed and does not discard a usable installation. See
[ADR0052](../adr/0052-retained-agent-installation.md).

Settings tab installation retains the supplied SettingsHandle. Feature-owned
pages retain their supplied settings and capabilities; Agent retains SandboxProbe.
Builtin fields, page controls, section diagnostics and settings observation
use that exact owner; window/page factories clone the installation. Per-window
observation keeps a weak view and originating window. Appearance picker callbacks
retain the same supplied policy through deferred opening and completion. Text fields
keep their 600 ms debounce and Enter/blur/deactivate/close triggers. Shared
SettingsTextField submits checked edits synchronously, observes physical receipts and
preserves newer draft generations when older completions arrive. Parent presentation
subscriptions render receipt diagnostics without requiring a settings publication.
NumberInput and Vault auto-lock controls retain their existing detached persistence
behavior. Settings consumers retain their supplied service handles. See
[ADR0053](../adr/0053-retained-settings-ui-installation.md) and
[ADR0054](../adr/0054-checked-settings-text-receipts.md).
Explorer panes and its settings page retain their original installation's settings
owner. The settings page uses a bounded variable-height viewport over rule indices, retains its input owners and measures visible rows; it reads shared typed settings snapshots and observes only the Explorer section. Indexing reads policy at the existing scan request phase, and a local pane
captures initial configured cwd before resolving home while retaining the original
navigation guard. Opening a context menu snapshots its label; selecting its file
open action reads the latest published policy from that same installation during
deferred execution. The pinned file target, native program opener and original
workspace/window stay fixed. A failed settings publication cannot change that rule.

Monitor installation registers its schema on the supplied settings owner before
models/pages read it. Per-window models retain that handle with the exact supplied
host, and weak publication subscriptions refresh the existing plan. Summary/details
read through their model; page editors use the same supplied policy. One watch,
metric union, host/session identity, eight retained histories and ten-second retry
behavior remain the model's responsibility. Other settings consumers retain their own supplied handles.
VaultView keeps its request generation, service and native-device authority private.
A private VaultForm owns the actual masked password/confirmation and auto-lock inputs
and local numeric validation. A confirmed submit clears both native password controls
before constructing the service future. Tab/lock/deactivate/close transitions use that
same control owner; late completion still checks the original view generation. Form
state stores no extra plaintext copy or policy cache. Auto-lock retains its existing
Enter/blur submission and detached physical-failure behavior.

## Owner settings pages

Terminal supplies its terminal, local-shell and SSH pages. Agent supplies the AI
page through its retained installation, including the pure SandboxProbe display
port. Shared UI owns Appearance widgets and the theme browser. Settings UI hosts
these supplied factories and feature guest pages; it does not own their controls,
policy validators or native dependencies. Builtin controls are created eagerly with
the Item, while guest pages retain their lazy creation and reuse. All builtin pages
flush before selection and before the current guest deactivates. A per-Item UI
feedback handle preserves the shared save diagnostic without exposing the host view.
The app retains workspace action registration for appearance pickers, preventing a
UI-to-workspace dependency cycle.

Live shell/search facts, remote listing generations, scan presentation and completion cursors
remain private owners with immutable queries. Captured container/snippet operations retain
their original host and paste authority. Agent jobs assemble their own original-executor
runner and expose readable immutable outcomes; sign-in cards retain the original prompt.

## Hubs

`nocterm-hubs-ui` holds the views of hubs and depends on `nocterm-hubs` and
`nocterm-hubs-model` for state, never on `nocterm-terminal` or the application
([ADR 0099](../adr/0099-windows-have-no-environments.md)). `register` puts its commands into a
window; the crate contributes no panel and no plugin.

- `ServersPage` is the Servers page of the settings (`servers`, composed into the checked catalog by
  the application). Each known server has a name field (saved on Enter or blur), a colour
  chooser, the status, and a read-only view of the trusted and, after a change, the presented
  fingerprint; "Sign out" and "Remove…" (confirmed) call the service. Nothing on the page accepts
  a certificate. With the hub agents service installed (`Installed::with_hub_agents`), the
  Agents tab edits the account's agents and providers through `HubAgentDirectory` and the Agent
  access tab shows the agent key and the agent servers with Check and Disconnect, through
  `nocterm-hub-agents`; without it both tabs say the build offers no agents.
- The palette commands `ManageServers` (opens that page, handled by the application),
  `SignInToServer` and `SignOutOfServer` (a picker over the signed-in servers) are actions of this
  crate.
- `SignInDialog` draws the steps of a `SignInSession`: address with an optional fingerprint,
  the pinned, public-authority or first-use trust (a self-signed certificate asks for an
  explicit "Trust and pin this certificate" beside the fingerprint, grouped for comparison), then the password
  form and a button for each single sign-on provider. The browser step opens the address from
  the service's event with `cx.open_url` and shows it with a copy button; cancelling or closing
  the dialog ends the wait. The last step is "Done".


A terminal CredentialProvider can capture an original native credential store and source lease at
Terminal construction. Reconnect retains that store, and association requires its
availability. Hub composition supplies an account-bound native store whose own
workers fence lookup and publication; a changing window vault is not authentication
for an existing terminal. See [ADR 0110](../adr/0110-local-history-environment-partitions.md).

### Account confirmation cards

`nocterm-hubs-ui` retains the recovery offer supplied with a displayed card in its callback. The service receives that same capability when the existing action is clicked; a replacement account receives no confirmation from an old card. See [ADR 0114](../adr/0114-native-captured-account-operations.md).
