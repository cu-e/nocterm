# Service layer

Part of the [architecture overview](../ARCHITECTURE.md).

Service crates own GPUI entities and background work but no views: they
depend on GPUI alone, never on the component library, the UI layer or features,
and UI/feature crates depend on them. `nocterm-store` owns ordered persistence
and synchronous quit capture for layout, settings, snippets, connection state and agent preferences/documents ([ADR 0013](../adr/0013-persistence-shutdown-service.md)).
`nocterm-agent-runtime` owns agent lifecycle
([ADR 0005](../adr/0005-agent-runtime-service.md)); `nocterm-agent-directory` owns
`AgentsHandle`, the one resolution of the injected agent catalog and the `ai`
settings that the runtime, panel and settings page read; `nocterm-snippets-store` owns
checked snippet publication over the shared persistence driver.
`SessionSource` retains an original descriptive account partition and the actual
immutable `ConnectionSource`. `SessionContext` and program host comparisons retain
that owner identity across repeated observation. It is not proof of authentication
and never reads the currently selected account.

`nocterm-workspace-ports` declares the terminal contracts, `SessionContext` and
`ConnectionSummary` with GPUI core alone; the workspace re-exports those ordinary
terminal contracts and keeps
`ConnectionDirectory`, which opens connections into a workspace
([ADR 0062](../adr/0062-terminal-contracts-below-the-workspace.md)).
ProjectTerminalOpen/Resolve/Session/Target and ContextSelectionError/ProjectConnectionError
also live in workspace-ports, imported directly without shell reexports. Targets retain
a captured GPUI destination and validator; workspace privately owns typed placement
and admission. Parent capture checks the actual view and advertised session epoch
([ADR0079](../adr/0079-project-terminal-contracts-below-shell.md)).
`nocterm-agent-chat` owns agent chats without views: `AgentThread`, the
`ChatRoster` of a window's selected and retained context chats and their lifecycle,
and the `ChatWorkspace` and
`SignInTerminal` ports the window shell implements
([ADR 0063](../adr/0063-agent-chats-below-the-panel.md)).
A leased chat records a system sleep notification (or a wall/monotonic clock gap)
as connection staleness. Before admitting a new prompt, it retires an idle local
agent lease through the existing release and restore path, retaining queued
prompts and background terminals. Running work is never replayed automatically.
The status notice distinguishes first-response waiting from received agent output,
with a single cancellable delay notice; stopping a silent turn marks the local
connection for retirement before a subsequent prompt.
The retained runtime receives a session-domain `CommandJobsFactory`. A chat creates
its own registry from that installation, and schedules the owned runners returned
by the injected command port. `nocterm-agent-tools` implements native execution;
the service retains approvals, original terminal authority and its GPUI watchdog.
No service depends on that adapter ([ADR 0106](../adr/0106-shared-terminal-tool-ownership.md)).
A chat also receives the injected `TransferRequests` port through the runtime services
and keeps its agent transfers in a private `OwnedTransfers` book bound to the original
`ExpectedSession` of both endpoint terminals; it captures their filesystems through
`TerminalFiles` and cancels a transfer whose endpoint was detached or replaced
([ADR 0128](../adr/0128-agents-transfer-files-through-the-shared-transfer-runtime.md)).

`nocterm-containers-service` owns `ContainerHosts`, the one watch of each host
connection's containers and images, shared by every window. Each watch is keyed by its
`HostExec`. It follows one engine event stream in the background and publishes completed
listings to the host entity. The first relevant event or refresh request starts a fixed
settle window. The watch lists only what changed and stops its programs when the last
holder lets it go.
A broken event stream can reopen immediately and refresh both lists. Repeated short
streams use the ordinary retry interval until a subscription stays open for that interval
([ADR 0131](../adr/0131-one-container-watch-per-host-connection.md),
[ADR 0171](../adr/0171-container-watches-recover-once-without-waiting.md)).

`nocterm-project-service` owns the checked workspace catalog (durable and session-only definitions) and the
open-window registry used to focus an already opened workspace. It uses
`Persisted` and the shared shutdown coordinator. Catalog bindings identify the
original committed definition so an old callback cannot open a changed folder
([ADR 0067](../adr/0067-project-tabs-with-inner-surfaces.md)). Temporary definitions
use checked memory-only publication and are excluded from durable snapshots
([ADR 0179](../adr/0179-temporary-workspaces-from-terminal-tabs.md)).
Preparation jobs retain their original source, operation and prepared result
independently of the creation view. A failed catalog publication can retry saving
without creating another resource. Process execution stays behind the supplied
preparation contract, including checked language/version selections; registry search
uses a separate narrow port and picker-local cache rather than preparation jobs.
Independent environment operations retain exact source authority, serialize tool
changes across workspace directories sharing an environment, and join the existing
shutdown admission/drain. They never invoke owned-container cleanup or modify the
catalog. Observed versions and progress are not persisted as catalog facts
([ADR 0075](../adr/0075-observed-workspace-environment-management.md)).
Explicit removal operations retain the original definition, binding and captured
resource source. Bounded per-resource admission ignores project folders and profile
aliases. Container acknowledgment precedes checked durable catalog removal;
resource failure retains metadata, while publication failure retains the known
effect and permits metadata-only retry. Both admission and queued application
check the original binding. Jobs survive dropped view receivers, freeze on shared
shutdown and never begin late publication after cancellation
([ADR 0078](../adr/0078-explicit-workspace-container-removal.md)).
Provider terminal resolution stays in app composition rather
than introducing a service dependency on UI
([ADR 0071](../adr/0071-provider-workspace-locations.md)).

`ProjectCreationSource` distinguishes genuine terminal receipts from explicitly
injected terminal-free local authority. The local constructor fixes HostLocator::Local;
remote creation always retains its original ExpectedSession. Receipt absence grants
no terminal capture authority ([ADR 0073](../adr/0073-terminal-free-local-workspace-creation.md)).

## Agents

The ACP AI panel uses four layers: `nocterm-ai` declares runtime-neutral agent
contracts, neutral protocol records and bounded context/tool rules; `nocterm-acp` maps the
protocol SDK to them and supplies subprocess and
authenticated local bridge adapters; the `nocterm-agent-runtime` service admits
connections, closes idle ones and coordinates document writes; `nocterm-agent-chat` supplies
threads and `nocterm-agent` the chat UI. App injects the adapter. The runtime knows no thread type: a thread
registers a `SessionClient` and applies the `SessionEvent`s the runtime emits,
synchronously and in order, while the runtime reads only a `ClientState`. The
host injects the service-layer `SettingsHandle` into runtime dependencies. Workspace re-exports the narrow terminal ports
of `nocterm-workspace-ports` and exposes `ConnectionDirectory` seams so the agent feature never imports other
features. The assistant group lives outside the tab dock and remains available with
no tabs; expansion replaces central content while preserving visible navigation
and the footer, without changing remembered docked widths.
`ConnectionDirectory` methods take the workspace as a weak handle and are called
outside workspace updates, because opening a connection updates the workspace.

A session's explicit activity observation can start or end an autonomous turn
without inserting a user prompt or granting a tool scope. A client-owned prompt
still settles on its own response; the latest observed activity is reconciled
before dispatching the next queued message. Repeated activity observations
without a phase change do not trigger a redraw. Session replacement clears the
observation.

Saved history starts as a catalogue of at most 200 metadata rows, with transcript
files as the source of truth. Obsolete metadata sidecars are ignored. Opening or
editing a row loads its document in the background. A shared loading permit
bounds hydration and archive search, including payloads awaiting GUI delivery;
inactive, clean documents can be evicted under a conservative 1 GiB installation
budget. Collection limits and a structural preflight also bound allocation from
small JSON elements: a document is limited to 256 MiB of structural cost and
128 MiB encoded, with up to 20,000 saved rows. The installation budget is shared
across windows and accounts, rather than copied from the single-document cap
([ADR0164](../adr/0164-chat-history-capacity.md)). These are admission ceilings,
not eager memory allocations or an aggregate disk quota.

Chat scope selects document ownership and history. The original workspace
surface selects the tool seat. A silent switch to shared history requires an
empty local repository across all partitions, no current claims and no retained
saves. The runtime fences new claims during inspection for publication and
through the preference write ([ADR 0187](../adr/0187-empty-workspace-history.md)).
On confirmed removal of private history the runtime
withdraws the affected claims, fences new ones and orders the local erase through
the shared document writer before publishing the preference
([ADR 0182](../adr/0182-workspace-chat-history.md)). All scopes use the existing local ACP connector, workdir preparation,
terminal sign-in and configured sandbox settings. AI-facing workspace metadata is read from the
chat's original live surface when preparing context, independent of selected tabs, and is
redacted alongside connection descriptions. A workspace scope does not
install another agent process or change provider authentication
([ADR 0069](../adr/0069-workspace-chat-launch-boundary.md)).

The client supplies a saved session's directory before connection startup.
Background startup schedules the injected `WorkdirResolver`; its adapter prepares
and validates that directory, and the resulting
root is used for the process, sandbox and resumed or fresh ACP session. Dormant
documents have no maintenance timer. Workspace events revoke execution access;
an execution watchdog runs only while structured commands are active.

Quit freezes normal writers and captures final immutable documents and deletion
tombstones before windows disappear. Serialization, ordered disk writes and
process cleanup then run in the background without consulting the application.
Active and already-closing processes start cleanup concurrently. Persistence and
cleanup share a bounded shutdown deadline; failures and timeouts are logged.

## Agent storage ownership

Runtime coordinates nine private responsibility owners rather than exposing
mutable persistence, admission and connection maps. `AdmissionState` owns its queue/task and a pure `AdmissionPolicy`; its effects become GPUI client events in Runtime. `AgentStateStore` uses
optimistic `Persisted` snapshots. `ChatStore` checks current document identity and
permanent deletion tombstones before admitting independent keys to one
`KeyedPersisted` worker; one chat failure does not stop unrelated chats.

The existing `save_chat` method returns typed acceptance: false for stale ownership,
true only after the keyed writer owns the immutable candidate. Revision-bearing
`SaveAdmitted`, `Saved` and `SaveFailed` events distinguish intake from physical
publication. Registry stamps are committed after intake succeeds. Capture retains
writer-owned intents when a client has nothing pending; shutdown returns captured
admission errors together with drained publication failures. Aggregation retains
the original primary StoreError in its standard source chain; the secondary
diagnostic stays separately inspectable, and both messages remain displayed. Normal detach leaves a
client registered when admission fails so its desired candidate can still be retried.
An older revision from the same current owner cannot replace a newer admitted intent.
`PersistenceFailure` classifies the original typed cause chain, including failures
wrapped by the writer. Memory pressure, busy history, a conversation's own limit,
unsupported storage, full disks and denied access remain distinct. The chat status
offers recovery guidance; capacity counts remain in typed errors and diagnostic logs.
Successful detach admission acknowledges its original client outside the Runtime
borrow even after unregistering it; candidate revision validation remains feature-owned.
AI disable finalizes session transitions before taking that durable capture.

Both snapshot and keyed policies use Store's common normal/captured disk
executor and gate. Ready capacity is 32 key tokens, with one newest retained
intent per dirty document; a full ready queue never drops accepted work. This is
not a 32-document limit or a constant total payload budget: client history/queue
validation owns per-document admission, and repository codecs retain the existing
128 MiB encoded/256 MiB structural bounds. The service retains one newest payload
per dirty key plus its immutable active operation; failed closed documents remain
until retry or capture. The installation's 1 GiB history admission accounts for
hydrated display and retained immutable writer payloads. Exact
physical key/owner/revision stamps are recorded before foreground acknowledgement.
Clean closed keys release their payloads; failed dirty keys remain through retry
or final capture. The existing snapshot receipt distinction is preserved: an
already published active prefix completes at its own revision; only a covering
final publication completes an unwritten prefix at the later revision.

The app preloads preferences through injected repositories. Catalog loading stays
lazy and bounded, with one shared hydration permit through GUI delivery.
`PreparedHistory` is an optional bounded construction input, not a mutable
Runtime fixture setter. Normal intake closes before shutdown client events;
a private capture transition checks the current owner and takes final snapshots
while App still exists. Normal session close and final capture share one lazy process-cleanup completion per
command handle. Final capture bypasses a blocked close acknowledgement and joins
cleanup already running; a previously failed normal attempt gets one final retry.
Late normal close joins the same attempt rather than invoking cleanup again.
Cleanup receipts retain the original typed AgentError through foundation SharedError,
including any native source already retained by its variant.
Favorites, chats and process cleanup start independently
under the host's one `ShutdownCoordinator` budget. Runtime installs no quit hook
or persistence deadline. See [ADR0022](../adr/0022-agent-storage-owners.md).

The runtime's private `UsageLimits` owner retains plan limits per agent from
accepted usage events. Each reported window replaces only its prior value;
missing or malformed metadata retains the last accepted limits. Opening a usage
card or finishing a prompt starts no native account polling. Provider credentials,
requests and session files remain under the agent's control
([ADR 0105](../adr/0105-provider-usage-through-acp-only.md)).

Runtime performs no native workspace filesystem or home lookup. Its startup task
checks cancellation before and after preparation and passes one resulting canonical
root to the process, session requests and connected event. Candidate connection
keys/serials remain unchanged when the prepared root is accepted. A late successful
connector still follows the existing retained orphan-cleanup completion.

## Connection publication

`nocterm-connections-store` owns checked profile admission, ordered profile/recent
publication and coupled shutdown capture. The feature re-exports its actual entity,
so installed views and credential callbacks retain identical ownership. Writers and
a `ConnectionClock` are explicit dependencies; editor inputs, native acquisitions,
settings storage and views stay outside this service.

Profiles use durable checked edits, recents use optimistic coalescing, and both
reuse `Persisted` and `ShutdownCoordinator` with the common 180-ms budget.
Each candidate applies pure authority transitions before the next candidate.
Incarnation, exact endpoint and manual icon/country stamps therefore retain
delete/re-add and A→B→A history even when one final capture serializes identical
profiles. Stamps and derived effects are internal; writers receive only `Profiles`.

The synchronous success hook applies derived recents before completing receipts
and publishes a supplied immutable projection into a distinct `ProfilePublications`
entity. It never rereads leased profile persistence or starts observation jobs.
Failed, rejected and unadmitted mutations cannot publish authority. Captured
background drain has no App/entity access; successful physical prefix/final
snapshots alone select recents effects through the existing two-event feed.
See [ADR0047](../adr/0047-connection-publication-authority-service.md).

## Profile replication

`ProfileReplication` in `nocterm-connections-store` keeps the saved profiles and a
`ProfileReplica` (a remote copy supplied by an adapter) in agreement. It observes
`ProfilePublications`, reads the replica's changes, plans with the pure three-way rules
of `nocterm-connections-model::replica` and applies the result: remote changes through
`ConnectionStore`'s checked writes, local ones through the port. The last agreed state is a
`Persisted<ReplicaState>` supplied and registered for shutdown by the application. A remote
change never echoes back, an unreachable replica is a status, concurrent changes repeat the
pass at most three times and an unreadable remote object never alters the local profile.
The account has one space: changes carry no scope, and of several changes to one profile in a
feed the later one stands ([ADR 0149](../adr/0149-agent-access-connects-with-saved-credentials-and-profiles-have-one-space.md)).
Feed acquisition runs off the foreground before planning, capped at 256 pages, 16,384 changes,
16 MiB of encoded payload plus metadata and a two-minute deadline. Non-progress, repeated or
oversized cursors fail without advancing the agreed cursor or applying a partial plan.
Planning borrows the local document and agreed snapshot in one foreground turn.
The in-memory Hub mirror applies a pass of new profiles in groups of up to 64.
The round prepares one group at a time on the background executor using the
domain profile size check, then checks expected absence at publication. A group
publishes its accepted entries together and records their agreement before the
next foreground turn. Rejected entries remain ahead of the cursor.
Agreed snapshots share their profile map until it changes. An unchanged cursor
skips persistence admission when the document is clean, while dirty state can retry.
Detaching clears the mirror in one checked publication, preserving remembered
folders and applying the usual recent-destination effects. The next attachment
starts its watch and feed only after successful clearing and agreement reset.
See [ADR 0101](../adr/0101-profiles-synchronize-through-a-replica-beside-the-local-document.md).

## Raw connection facts

`FactsService` in `nocterm-connections-store` owns optimistic persisted Known data,
immutable raw flag state and bounded native job reservations. The supplied background
executor runs only native ports/data. Foreground tickets read the distinct committed
profile carrier, narrow enabled/published-revision policy and captured original source
at every admission and completion. Endpoint/incarnation/manual-override stamps retain
intermediate history; original Item/session authority cannot renew through another
window, equal filesystem Arc or a profile-only flag request. A newer original epoch
may admit its own job without releasing or clearing obsolete physical jobs.

All windows share 32 physical slots. Atomic paired OS/location reservation precedes
capability decisions; stale work retains slots until actual completion. Rotating weak
source cursors reproject on capacity delivery, preserving pending paired reservations
and alternating raw flag/probe lanes. There is no native cancellation guarantee,
production pool, hidden runtime/global lookup or waiting filesystem request queue.

Raw CountryCode flag requests are independent of live sessions and detection policy:
startup batches distinct persisted keys and reads manual choices once. Subsequent
manual choices are admitted when the committed profile projection advances.
Editor drafts can request a country directly. DNS/GeoIP and OS require an original
connected matching session. A terminal
flag negative result is cached; image decoding/presentation stays in the feature.
Known capture reuses Persisted/ShutdownCoordinator; closing blocks admissions and
late completions from mutating captured data. See [ADR0048](../adr/0048-guarded-connection-facts.md).

Immutable FactWorkload queries expose physical work and retained original-source
metadata. The logical ledger prunes original Item/epoch/session lifetime separately
from full profile/policy validity; retaining an FS cannot retain closed Item metadata,
and changing association/policy cannot renew a live capability's OS once marker.
Feature ItemsChanged schedules App-deferred reprojection outside the Workspace
subscriber lease; original receipt validity checks are still synchronous.

Connections read-only refusals retain the original loaded diagnostic allocation
through foundation `SharedError`; standard sources reach the concrete storage
error and its native cause. Publication rejects edits without replacing diagnostic
identity, profile authority or the malformed source file.

Agent runtime installation exposes immutable scope-bound `RuntimeHandle` views
of one private Runtime entity. History readers capture the original context before
async work, while favorites, settings and usage remain installation services.
Catalog snapshots retain their scope and load generation; stale results cannot
replace newer ones. The catalog owner reserves at most 32 live metadata payloads,
including pending requests and caller-retained old snapshot generations. Unretained
completed entries can be evicted, and capacity refusal leaves the current snapshot
untouched before I/O. The one shared HistoryGate is independent of that metadata
budget ([ADR0066](../adr/0066-scoped-chat-storage.md)).

Archive rows retain an index into their original accounted CatalogSnapshot instead
of copying a complete summary per roster. Prepared General records transfer one
at a time through the original document claim. A single installation history
admission counts live histories across contexts/windows, remaining prepared bodies
and distinct immutable active/latest writer snapshots. Shared subparts may be
conservatively counted more than once. Shown chats remain protected and each chat
owns its durability/lease/error eviction gates. Capacity refuses before hydration
mutates its requester. New live output retains existing per-chat limits; the
admission budget does not claim a hard total-heap limit. Store's borrowed
retained-values observer supplies ownership facts without a second writer map.

ChatRoster retains original context collections, releases quiet hidden archive
entities and drops empty inactive collections. A committed outer surface selects
one projection; retained threads keep immutable original dependencies. Accepted
archived forks complete in their original collection while another context is
visible. Global AI disable captures and releases all retained collections.

Chat factories reserve `(LocalEnvironment, ContextId, chat UUID)` before constructing an entity.
Noncloneable claims bind the original registry, window and incarnation; dropping a
pending claim rolls back only that reservation. Duplicate opens return the original
window, deletes seal only their scoped key, and restart requires the exact previous
owner. Every window lists the chats other windows hold (`RuntimeHandle::held_elsewhere`,
observed through weak handles); opening one moves it while it neither works nor shows in
its window (a replacement claim from this window, `HolderEvent::Moved`), otherwise asks its window to show it
(`HolderEvent::Reveal`) ([ADR0152](../adr/0152-every-window-lists-every-chat-and-a-chat-moves-to-the-window-that-opens-it.md)). Immutable ChatDocument identity, writer keys and completion checks retain the
same scope. Imported General documents retain their original transcript format
through edits and restart; new chats and forks use v3 with captured Local environments. Catalog rows declare a
typed transcript version separately from the rebuildable cache schema. Activation
and bridge registration check the original scoped chat owner. Every scope then
uses the same existing local connector and preparation; terminal tools stay attached to their original workspace membership.
Runtime registers AiSettings on its supplied settings handle before its first
registry read. Settings observation uses a weak runtime; the feature installation
owns that subscription. Shutdown capture returns existing App-free work, and no
runtime global selects a deferred operation's recipient. Service signatures use
only neutral records ([ADR0052](../adr/0052-retained-agent-installation.md),
[ADR0066](../adr/0066-scoped-chat-storage.md)).

SettingsHandle supplies additive edit_checked and update_checked operations over the
same Persisted worker. Checked callbacks run at the actual ordered document base;
an error discards all candidate mutations before semantic revision bookkeeping or
physical write. Typed section edits register/read their section, apply the callback
to a clone and insert its sanitized value only on success. Memory edits publish
synchronously; durable receipts retain the existing queue/backend timing and return
semantic settings revisions, including unchanged revisions for successful no-ops.
The original infallible edits and their consumers retain their behavior. Typed section observers retain one immutable section snapshot and skip unrelated published revisions; global revision observers remain available for receipts and multi-section consumers. Dev-only
store test-support supplies the shared first-write gate and snapshot recording used
by service and UI persistence fixtures.

Transient flag acquisition failures retry at most three times with shared cooldown scheduling
(five seconds, then thirty seconds). Missing/invalid responses stay negative; repeated view
requests do not start another attempt before the cooldown. Ready bytes retain source identity
for bounded presentation caches.

## Snippet library publication

`nocterm-snippets-store` owns the viewless library and exposes `SnippetsHandle`.
Prepared acquisition retains missing-versus-malformed distinctions and validates the
whole library; malformed or invalid input becomes an empty read-only projection with
its original shared diagnostic. The service admits checked record save/delete against
the shared Persisted driver: durable queue32 and immediate memory publication retain
expected-record conflict and final capture semantics. It has no native I/O, UUID
generation, view, settings policy or shutdown hook. Composition supplies its snapshot
writer and registers the same participant once. See
[ADR0055](../adr/0055-snippet-storage-boundaries.md).

## User plugin host

`nocterm-plugin-ports` declares `Observe<C>`, `Apply<C>` and `Surface`, and `PluginProviders`, the
immutable record of one window's providers that only the application's composition builds.
`nocterm-plugin-host` owns the `PluginHost` entity: grants, the sampling cadence, the effect
queue with gesture tokens, rate limits and the apply-time re-check, fault counting, the caps on
installed/enabled plugins and renders, and the `PluginRecords` and `PluginData` ports with
their documents. Production receives prepared native packages/runtime instances; accepted
management results await actual persistence receipts. Destructive data changes hold affected
host mutations through physical completion. A successful render hands off the checked view
to the renderer ([ADR 0168](../adr/0168-plugin-views-carry-validation-to-the-renderer.md)). See
[ADR0141](../adr/0141-versioned-plugin-publication.md).
Built-in runtimes borrow the installed plugin's storage during the synchronous call. The host
assembles the other snapshot fields and resolves guest-visible settings directly from the stored
fields ([ADR 0172](../adr/0172-runtime-calls-borrow-host-snapshot-data.md)).
Host-originated events invalidate the views of the guest that handled them. The window driver
coalesces these refresh requests, and the installed-plugin catalog follows management changes.
Completed HTTP answers retain their existing in-flight slot until delivery. The host drains
them in completion order and yields to platform input between slices of slow guest calls.
Neither does I/O; the application implements the two storage ports over the shared persistence
service. For a developer session (`nocterm plugin dev`) the host also offers `SessionRecords` and
`SessionData`, in-memory implementations of the same two ports: composing them leaves the host no
path to a file, so the records and data of a session are unsaved by construction. The application
also keeps the session's `settings.toml` edits in memory; everything else (connections, snippets, the
vault, saved workspaces, installed themes, layout sizes, keymap, recordings) saves as usual
([ADR 0092](../adr/0092-plugin-sdk-and-developer-sessions.md)). The application constructs the host in one
place, `UserShell::install`, which a held run (`--safe-mode`, or `[plugins] user_plugins` not set)
leaves without a host, runtime, records, data or package store
([ADR 0093](../adr/0093-user-plugins-start-off-and-the-api-stays-compatible.md)). A provider lives in the crate
whose state it reads and is passive: it answers from
what the user's own UI already holds (never reading an entity that may be updating) and never
starts a sampler, watch or connection
([ADR 0090](../adr/0090-user-plugin-host-and-passive-providers.md)). The isolation rules for both
crates are in the [guardrails](guardrails.md#isolation-of-the-plugin-crates).

## Hubs

`nocterm-hubs` owns what the application knows about hubs over time, without views or I/O. It
reaches a hub only through the `HubTrust`, `HubSignIn`, `AccountDevices` and `AccountKeyLock`
ports of `nocterm-hubs-model`, passed in `Deps` by the composition, and reads and edits the `[hubs]`
section through `SettingsHandle`. `install` registers the section and returns an `Installed`
with the one `Hubs` entity every window shares ([ADR 0099](../adr/0099-windows-have-no-environments.md)). The registry subscribes to the hubs section only; metadata edits keep existing entries in place, and membership changes reconcile by canonical address while retaining current status and attempts.

- `Hubs` lists the known servers in the order of the settings with a `HubStatus` for each:
  `SignedOut`, `Connecting`, `Online`, `Offline` with the time of the next attempt, `Revoked`,
  `TrustFailed` and `UpgradeRequired`. A hub that does not answer is retried with growing delays
  (2 s up to 60 s). A changed certificate is never retried, a revoked device erases its
  credentials and is not retried, and a signed-out hub waits for the user. Every window of a
  hub uses one connection and one status.
- `SignInSession` owns the order of one sign-in: address, certificate trust (`trust::decide`
  of the model), then a password or the browser. A view only draws its step and sends its
  inputs. A browser sign-in reports the address to open as an event, so the view opens it,
  and dropping the session cancels the wait. After success the server enters `[hubs]` in one
  checked edit; if saving fails the credentials just created are erased and the failure is
  `SignInError::Save`. An address that is listed already is refused (`SignInError::AlreadyKnown`):
  a known server keeps the certificate it was pinned with, and one whose certificate changed is
  removed before signing in again. Signing in again to a known server goes through its row, with
  a fixed address.
- Managing known servers is one call each: `set_label` and `set_color` are one checked edit of
  `[hubs]`; the label is cleaned by the record's own rule and an empty one shows the address.
  `sign_out` erases the credentials and keeps the record, so the status becomes `SignedOut`.
  `remove` erases the credentials first and then edits the settings; if the edit fails the hub
  connects again, so its status shows the truth. A certificate is never edited here: a changed
  one can only be removed.

The service holds no secrets: device keys and tokens stay in the adapter's private files. It
installs no global, registers no quit handler and writes the settings through the same
persistence service as every section.

Local history views retain `LocalEnvironmentAccess` and independent `ContextId`
coordinates. `RuntimeHandle` views share one installation Runtime and its global
budgets. Claims, readers and deferred callbacks retain original account leases;
new actions recapture after unlock through `LocalAccountSourceFactory`.
See [ADR 0110](../adr/0110-local-history-environment-partitions.md).

TerminalInfo carries captured account provenance independently of vault availability
and ExpectedSession. Chat workspace providers filter full source equality and
currentness before exposing state or capabilities to a requester. Native terminal
providers recheck their retained source immediately before capability effects.

### Original recipients of account confirmations

`nocterm-hubs` carries native recovery offers unchanged through registry and sign-in session actions. Confirmation consumes the displayed capability; it does not reconstruct authority from HubId, grantor account or fingerprint. Registry and sign-in actions await the native publication receipt before reporting success, and retain the original source checks across that wait. See [ADR 0114](../adr/0114-native-captured-account-operations.md) and [ADR 0140](../adr/0140-offer-confirmation-publication.md).

## Hub agents

`nocterm-hub-agents` owns one `HubAgents` entity shared by every window: per tracked hub, the
agents and agent servers as last listed (a failed listing keeps the last lists and reports its
problem), the follow of the hub's chat list (re-subscribed with growing delays, ending when the
hub is untracked) and the launches of its agents as ordinary `AgentLaunch`es, which the agent
installation offers in that hub's windows only. It emits `Changed` when a hub's lists change and
`ChatsChanged` on server hints, so history requests a fresh catalog for that hub. It emits
`ChatCatalogPublished` when that hub's local cache is updated, so history can read the published
rows directly. A pending server hint retains its captured login and takes precedence over cache
publications while that login is current. Agent access
of a saved server is a transition of the same entity: `session_open` says whether a session to
it is open, `grant_access` writes the agent key's line through that session (`AgentHosts` of
`nocterm-ssh-keys`) and only then records the
server on the hub with the host key this device recorded; `withdraw_access` removes the line
while a session is open and the record always. The hub's answer replaces the server's row at
once ([ADR 0148](../adr/0148-hub-chats-run-on-the-hub-and-use-the-agent-chat-ui.md)).

## Shared monitor collection

`nocterm-monitor-service` owns raw collection by actual captured executor and host/container
scope. Consumer subscriptions contribute metrics and cadence; the union and fastest cadence
select one generation-bound watch. One latest raw reading is shared, while feature models
retain their own histories and samplers. The last subscriber cancels native work and the
installation registry retains weak references. Descriptive host names cannot merge authority.
A collector that produced spaced readings gets a retry after one second when it ends.
Short-lived collectors use the ten-second interval after that attempt.
A collector can earn another early retry by reporting data over ten seconds.
See [ADR0138](../adr/0138-shared-captured-monitor-collection.md).
