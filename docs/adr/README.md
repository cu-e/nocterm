# Architecture decision records

Each record states one accepted decision: its context, the decision, the
alternatives rejected and the consequences. Records are not edited after
acceptance; a later record supersedes an earlier one.

| # | Decision |
| - | -------- |
| [0001](0001-settings-sections.md) | Settings are typed sections owned by the crates that use them |
| [0002](0002-commands-through-dispatch.md) | Item commands are GPUI actions dispatched to the command item |
| [0003](0003-credential-store-port.md) | Terminals reach saved credentials through a port |
| [0004](0004-write-queue.md) | Persisted files share one bounded write queue |
| [0005](0005-agent-runtime-service.md) | The agent runtime is a service crate reached through a client port |
| [0006](0006-workspace-ports.md) | The side panel is a state machine; tabs open through a session factory (side-panel slot superseded in part by 0081) |
| [0007](0007-bootstrap.md) | One bootstrap for the application and its GUI tests |
| [0008](0008-code-limits.md) | Function size and complexity limits shrink a grandfathered list |
| [0009](0009-thread-composer.md) | A chat's composer state is kept apart from its conversation |
| [0010](0010-session-lifecycle.md) | A chat's session is a pure state machine, connected when shown (configuration ownership amended by 0011 and new-chat defaults by 0183) |
| [0011](0011-chat-configuration.md) | A chat owns its configuration, and every shown chat connects |
| [0012](0012-architecture-debt-ratchets.md) | Architectural debt is an exact inventory that may only shrink |
| [0013](0013-persistence-shutdown-service.md) | Ordered persistence and quit capture belong to a service |
| [0014](0014-vendor-source-replay.md) | Vendored sources replay from authenticated archives and ordered patches |
| [0015](0015-private-file-publication.md) | Private file publication shares one staged, atomic mechanism |
| [0016](0016-vault-storage-boundary.md) | Vault format and rules are independent of storage and lifecycle |
| [0017](0017-local-filesystem-capabilities.md) | Native filesystem capabilities are injected through pure session ports |
| [0018](0018-transfer-runtime-capabilities.md) | Transfer execution is an adapter over held filesystem and retryable publication ports |
| [0022](0022-agent-storage-owners.md) | Agent storage adapters and private lifecycle owners share persistence execution (numeric history ceilings superseded by 0164) |
| [0025](0025-native-program-opener.md) | External local programs have an explicit bounded native owner |
| [0026](0026-workspace-state-owners.md) | Workspace transitions belong to private state owners with explicit shared layout (Sidebar and RightPanelSlot superseded in part by 0081) |
| [0027](0027-connection-observation-ports.md) | Pure connection observation contracts and network I/O adapter |
| [0028](0028-theme-library-boundary.md) | Pure theme domain model, adapter registry and theme service |
| [0029](0029-output-recording-shared-driver.md) | Bounded append persistence and output recording |
| [0031](0031-archive-hydration-owner.md) | Hydrated archive and history permit state belong to a single owner (numeric resident ceiling superseded by 0164) |
| [0032](0032-narrow-terminal-ports.md) | Separate terminal ports bind approvals and secret answers to original Item/session/prompt epochs |
| [0033](0033-native-agent-sandbox-capabilities.md) | Inject native workspace preparation and fail-closed sandbox launch capabilities |
| [0034](0034-chat-config-composer-owners.md) | Per-chat configuration and composer transitions have private feature owners |
| [0035](0035-injected-image-codecs.md) | Inject bounded native image codecs and bind preview delivery to request generations. Display representation amended by [0176](0176-agent-previews-use-bounded-pixels.md) |
| [0036](0036-connection-profile-native-boundary.md) | Connection documents and native values use explicit domain ports |
| [0037](0037-chat-document-semantic-revisions.md) | Durable chat revisions, pending candidates and capture have separate ownership |
| [0038](0038-private-terminal-state-owners.md) | Private terminal state owners commit input and presentation after captured session admission |
| [0039](0039-remote-os-observation-boundary.md) | Remote OS observation uses checked identities and an injected bounded adapter |
| [0040](0040-native-chat-metadata.md) | Native chat identity and timestamps use explicit host capabilities |
| [0042](0042-terminal-installed-dependencies.md) | Terminal sessions retain explicit installed providers and settings across windows |
| [0043](0043-retained-connections-installation.md) | Connection views retain explicit owners, settings and subscription lifetimes |
| [0044](0044-private-thread-coordination.md) | Private chat owners return named coordination effects |
| [0045](0045-private-panel-view-owners.md) | Private panel view owners retain controls and original completion authority |
| [0046](0046-shared-concrete-error-causes.md) | Shared error causes retain the original concrete error in standard source chains |
| [0047](0047-connection-publication-authority-service.md) | Connection publication service preserves committed profile authority histories |
| [0048](0048-guarded-connection-facts.md) | Original-source guarded raw facts and bounded connection jobs |
| [0049](0049-bounded-panel-coordination.md) | Private panel membership, notice tasks and finite presentation operations |
| [0050](0050-retained-snippet-installation.md) | Snippet views retain their original installation and private draft controls |
| [0051](0051-retained-keymap-installation.md) | Keymap pages and directory actions retain supplied ownership across windows |
| [0052](0052-retained-agent-installation.md) | Agent views retain runtime, policy and host installation authority |
| [0053](0053-retained-settings-ui-installation.md) | Settings UI retains its supplied settings installation |
| [0054](0054-checked-settings-text-receipts.md) | Native settings text owns checked publication receipts |
| [0055](0055-snippet-storage-boundaries.md) | Native snippet documents and viewless publication have separate owners |
| [0056](0056-owner-settings-pages.md) | Settings controls and pure schemas live with their actual owners |
| [0057](0057-checked-settings-catalog.md) | Checked ordered settings catalogs and explicit settings composition (page list and navigation superseded in part by 0086, Appearance sections by 0087) |
| [0058](0058-neutral-agent-protocol-boundary.md) | Agent protocol types stop at the ACP adapter |
| [0059](0059-architecture-procedure-skills.md) | Architecture rules are applied through committed procedure skills and guards (orchestration/resources superseded by 0132; procedures refined by 0135) |
| [0060](0060-ssh-jump-host-routes.md) | SSH jump-host routes are resolved from saved profiles before opening and established by the SSH adapter |
| [0061](0061-agent-profiles-and-directory.md) | Agent profiles, an injected catalog and one directory of available agents |
| [0062](0062-terminal-contracts-below-the-workspace.md) | Terminal and connection contracts live below the window shell |
| [0063](0063-agent-chats-below-the-panel.md) | Agent chats live in a service crate below the panel |
| [0065](0065-retained-context-surfaces.md) | Context surfaces retain their native dock and original callback authority (whole-window selection superseded by0067) |
| [0066](0066-scoped-chat-storage.md) | Scoped chat authority precedes payload discovery in versioned storage |
| [0067](0067-project-tabs-with-inner-surfaces.md) | Workspaces are outer connection tabs with independent inner terminal surfaces (footer order superseded in part by 0083; extended by 0179) |
| [0069](0069-workspace-chat-launch-boundary.md) | Workspace chat scope preserves the existing local agent launch lifecycle |
| [0070](0070-original-workspace-connection-recovery.md) | Workspace authentication belongs to its inner terminal |
| [0071](0071-provider-workspace-locations.md) | Workspace locations retain provider identity and session authority |
| [0072](0072-shared-directory-selection.md) | Directory selection shares read-only rules, adapters and controls |
| [0073](0073-terminal-free-local-workspace-creation.md) | Terminal-free workspace creation uses explicitly injected local authority |
| [0074](0074-captured-host-image-search-and-language-versions.md) | Image search and language versions retain captured host authority |
| [0075](0075-observed-workspace-environment-management.md) | Workspace tool changes retain explicit environment authority |
| [0076](0076-container-filesystem-capability.md) | Container files use a scoped session filesystem capability |
| [0077](0077-selected-workspace-monitoring.md) | Resource monitoring follows the selected workspace environment |
| [0078](0078-explicit-workspace-container-removal.md) | Explicit workspace container actions precede checked metadata removal |
| [0079](0079-project-terminal-contracts-below-shell.md) | Project terminal contracts live below the shell with captured typed placement |
| [0080](0080-project-adapter-ownership.md) | Project resource, environment and filesystem adapters have separate owners |
| [0081](0081-panel-groups-own-side-panels.md) | Panel groups own the window's side panels |
| [0082](0082-system-plugins-and-core-contributions.md) | Built-in shell contributions are core or belong to a system plugin in one checked catalog |
| [0083](0083-zoned-status-bar.md) | The status bar is zoned and drawn from a layout resolved against the plugin catalog |
| [0084](0084-layout-presets-are-app-wide-settings.md) | Layout presets are app-wide settings that every window follows |
| [0085](0085-one-plugin-model-with-separate-trust-tiers.md) | System and user plugins share one contribution and settings model, with separate trust tiers |
| [0086](0086-plugin-enablement-and-the-plugins-page.md) | Plugin enablement is app-wide and the Plugins page lists plugins with their own pages nested under it |
| [0087](0087-status-bar-and-panels-editor.md) | The status bar and panels are edited in Appearance through the layout rules |
| [0088](0088-wall-clock-contract-and-the-clock-plugin.md) | The wall clock is a foundation contract read by a local adapter, and the Clock is a plugin |
| [0089](0089-user-plugin-contract.md) | User plugins are declarative packages over a closed, isolated contract (the label inside a panel superseded by 0154) |
| [0090](0090-user-plugin-host-and-passive-providers.md) | The plugin host brokers every effect, and providers only read what the UI already shows |
| [0091](0091-user-plugin-code-runs-in-process-on-wasmi.md) | User plugin code runs in-process on wasmi behind the runtime port |
| [0092](0092-plugin-sdk-and-developer-sessions.md) | The plugin SDK is a guest-only crate, and a developer session keeps its plugin and settings in memory |
| [0093](0093-user-plugins-start-off-and-the-api-stays-compatible.md) | User plugins start off, safe mode beats the switch, and the API surface stays compatible (a held run without the install button superseded by 0153; the separate User section superseded by 0154) |
| [0094](0094-panels-stand-alone-and-the-bar-preview-is-the-editor.md) | Panels stand alone or in groups the user makes, and the bar preview is the editor |
| [0095](0095-attached-sessions-restore-and-detach.md) | Attached sessions restore their screen and detach on close |
| [0096](0096-hub-contract-outside-the-workspace.md) | The hub contract lives outside the workspace and only the hub adapter speaks it |
| [0097](0097-a-window-belongs-to-one-environment.md) | A window belongs to one environment, local or one hub (superseded by 0099) |
| [0098](0098-windows-and-their-environments-are-restored-after-a-restart.md) | Windows and their environments are restored after a restart (superseded by 0099) |
| [0099](0099-windows-have-no-environments.md) | Windows have no environments: hub sessions live in the ordinary window (supersedes 0097 and 0098; superseded by 0104) |
| [0100](0100-the-hub-is-a-route-step.md) | The hub is a route step: the first connection of an SSH route can be a relay (relay node superseded by 0148) |
| [0101](0101-profiles-synchronize-through-a-replica-beside-the-local-document.md) | Profiles synchronize through a replica beside the local document (scopes superseded by 0149) |
| [0102](0102-ssh-keys-are-kept-in-the-vault.md) | SSH keys are kept in the vault; the editor receives them through `VaultSshKeys` |
| [0103](0103-account-data-is-sealed-on-the-device.md) | Account data is sealed on the device: the hub keeps ciphertext, and one chosen server keeps the vault and the profiles |
| [0104](0104-a-window-shows-one-environment.md) | A window shows one environment: this computer or the account of one hub (supersedes 0099) |
| [0105](0105-provider-usage-through-acp-only.md) | Provider usage reaches Nocterm only through ACP (partially supersedes 0061) |
| [0106](0106-shared-terminal-tool-ownership.md) | Terminal byte state and command execution have shared headless owners |
| [0107](0107-cloud-run-authority-and-host-controlled-ports.md) | Cloud run authority and effects have pure owners and host-controlled ports (superseded by 0148) |
| [0108](0108-explicit-cloud-api-engine.md) | Cloud API engines expose completed turns to the host (superseded by 0148) |
| [0109](0109-native-cloud-journal-and-effect-recovery.md) | Cloud commits and retained effects share one native durable journal (superseded by 0148) |
| [0110](0110-local-history-environment-partitions.md) | Local history captures its device or account environment |
| [0112](0112-purpose-bound-ssh-login-and-captured-sources.md) | Purpose-bound SSH login and captured connection sources (superseded by 0148) |
| [0113](0113-account-bound-journal-catalog.md) | A native journal belongs to one account/runner and authenticates its complete chat catalog (superseded by 0148) |
| [0114](0114-native-captured-account-operations.md) | Native account workers and displayed confirmations retain their original recipient |
| [0115](0115-retained-physical-terminals.md) | Physical terminals outlive immutable run views (superseded by 0148) |
| [0116](0116-signed-cloud-baseline-publication.md) | Cloud retention activates a stored signed baseline before deleting its native prefix (superseded by 0148) |
| [0117](0117-contained-local-tool-processes.md) | Cloud local tools receive an explicit contained process capability (superseded by 0148) |
| [0118](0118-account-encrypted-cloud-hub-bootstrap.md) | Cloud hub trust bootstraps from the normal encrypted account (superseded by 0148; earlier: device-flow freshness and work leases superseded by 0144) |
| [0119](0119-agent-ssh-ca.md) | A personal SSH CA lets cloud agents reach the user's servers (superseded by 0148; earlier: single principal superseded by 0145; desktop CA signer and document by 0147) |
| [0120](0120-cloud-agent-catalog-in-the-chat-menu.md) | The Cloud agent catalog lives in the new-chat menu (superseded by 0148) |
| [0121](0121-managed-pools-as-a-trusted-gateway.md) | Managed pools are a trusted gateway with per-lease broker tokens (superseded by 0148) |
| [0122](0122-cloud-chat-creation-protocol.md) | Cloud chats are created on the device and claimed by the runner on key admission (superseded by 0148) |
| [0123](0123-runner-control-channel.md) | The managed runner reads per-chat broker tokens from a framed control channel (superseded by 0148) |
| [0124](0124-managed-execution-containment.md) | Managed execution runs tools in nested containment behind the host broker (superseded by 0148) |
| [0125](0125-cloud-agents-tail-account-keys-journal-horizon-own-runner.md) | Account-key lock port, journal v6 horizon and own-runner placement (journal version rule superseded by 0143; journal horizon and own runner superseded by 0148) |
| [0126](0126-own-runner-provider-lease.md) | A device leases a personal agent's key to the own runner (superseded by 0148) |
| [0127](0127-managed-runner-agent-policy.md) | The managed runner enforces the agent definition policy from boot v2 (superseded by 0148) |
| [0128](0128-agents-transfer-files-through-the-shared-transfer-runtime.md) | Agents transfer files through the shared transfer runtime, relaying between servers |
| [0129](0129-the-device-allows-a-queued-run-to-use-the-model.md) | The device allows a queued Cloud run to use the model (superseded by 0148; earlier: projection placement superseded by 0144) |
| [0130](0130-cloud-agents-only-in-hub-windows.md) | Cloud agents are offered only in the window of their hub (superseded by 0148) |
| [0131](0131-one-container-watch-per-host-connection.md) | One container watch per host connection, relisted only for listing changes |
| [0132](0132-proportional-agent-workflows-and-local-resources.md) | Agent procedures scale to impact and machine resources remain local (supersedes process/resource rules of 0059; document organization refined by 0135) |
| [0133](0133-cloud-chats-in-the-history-column-and-seats-woken-for-prompts.md) | Cloud chats are listed in the history column, and a prompt wakes its seat (superseded by 0148; earlier: row titles and projection superseded by 0144) |
| [0134](0134-one-composer-for-every-conversation-and-pending-prompts.md) | One composer for every conversation, and pending prompts in the transcript (superseded by 0148; earlier: projection placement superseded by 0144) |
| [0135](0135-responsibility-and-cost-guided-agent-work.md) | Agent procedures verify responsibility and runtime cost; gate owns the detailed check matrix |
| [0136](0136-shared-bounded-streams-and-tool-result-formats.md) | Bounded byte collection and terminal-tool result formats have shared owners |
| [0137](0137-observed-configuration-publication.md) | Settings and profiles reject publication against an externally changed owned document |
| [0138](0138-shared-captured-monitor-collection.md) | Resource monitoring shares one raw collection per captured executor and scope |
| [0139](0139-cooperative-authorized-keys-edits.md) | SFTP authorized-keys editors coordinate with a fixed no-clobber remote lock |
| [0140](0140-offer-confirmation-publication.md) | Displayed key confirmations await bounded native publication |
| [0141](0141-versioned-plugin-publication.md) | Plugin records select immutable package versions and await actual completion |
| [0142](0142-live-transcript-and-image-admission.md) | Live transcript and image preparation admit aggregate growth before expensive work (numeric transcript byte ceiling superseded by 0164) |
| [0143](0143-the-runner-publishes-chat-summaries-journal-v7.md) | The runner publishes signed chat summaries to its directory; journal v7 (superseded by 0148; earlier: journal version rule superseded by 0145) |
| [0144](0144-the-device-side-runs-on-the-contract-device-core.md) | The device side of Cloud chats runs on the contract's device core; hub-io is a thin adapter (superseded by 0148; earlier: request signer, outbox and first-freshness rule superseded by 0146) |
| [0145](0145-per-server-ca-principals-and-runner-certificate-sessions.md) | Per-server CA principals, chat SSH bindings and runner certificate sessions; journal v8, boot v3 (superseded by 0148; earlier: SSH row class, boot host-key rule and journal version superseded by 0147) |
| [0146](0146-device-transport-and-resumable-commands.md) | Cloud effects go through the hub client; commands resume after a restart (superseded by 0148) |
| [0147](0147-desktop-answers-bound-chats-and-runs-prompts-on-bound-servers.md) | The desktop binds chats to servers and answers their certificate requests; prompts run on bound servers; journal v9 (superseded by 0148) |
| [0148](0148-hub-chats-run-on-the-hub-and-use-the-agent-chat-ui.md) | Hub chats run on the hub and use the agent chat UI; the Cloud runner, organizations and administrator keys are removed (Agent access without an open session superseded by 0149; the web panel's credential used once superseded by 0150) |
| [0149](0149-agent-access-connects-with-saved-credentials-and-profiles-have-one-space.md) | Agent access connects with the saved credentials, rows show the agents' state, and profiles have one space (supersedes parts of 0101 and 0148) |
| [0150](0150-an-accounts-servers-keep-their-secrets-in-its-vault.md) | An account's servers keep their secrets in its vault: the web panel saves what it connects, the editor keeps a typed password, no list of unsaved agent servers (supersedes part of 0148) |
| [0151](0151-a-saved-password-signs-in-to-the-servers-it-lists.md) | A saved password signs in to the servers it lists; records are renamed and passwords shared without their secret |
| [0152](0152-every-window-lists-every-chat-and-a-chat-moves-to-the-window-that-opens-it.md) | Every window lists every chat; a resting chat moves to the window that opens it, a working or shown one is shown in its own window |
| [0153](0153-toolbars-and-user-plugin-requests-timers-and-terminals.md) | Toolbars along the tab area; user plugins send requests to an address the user typed with a secret they never read, set timers and own terminal tabs an AI chat can attach to; the Plugins page installs from a button or the plugins folder (supersedes part of 0093; its two switches superseded by 0154) |
| [0154](0154-plugin-views-use-the-applications-components-and-external-plugins-share-the-plugins-page.md) | Plugin views are built from the application's components and glyphs, the shell writes a panel's provenance beside its title, effects apply after the host's update, and external plugins share the Plugins list with one switch (supersedes parts of 0089, 0093 and 0153) |
| [0155](0155-a-plugin-terminal-tab-can-serve-files-to-the-file-browser-and-ai-chats.md) | A plugin's terminal tab can serve files: the file browser and attached AI chats use them through the session's file system, requests and answers are checked both ways, and bytes travel as base64 |
| [0156](0156-agents-work-with-the-files-of-terminals-that-run-no-programs.md) | Agents read and change the files of attached terminals that serve files but run no programs, through MCP file tools a chat offers only while such a terminal is attached |
| [0157](0157-a-plugin-terminal-tab-carries-the-plugins-bar-along-one-edge.md) | A plugin's terminal tab carries the plugin's bar along one edge (`terminals.bar`), drawn by the contribution the tab reports to with the snapshot naming the terminal; the ABI stays 1 |
| [0158](0158-a-plugin-toolbar-keeps-to-its-own-tabs-and-the-user-places-it.md) | A plugin's toolbar keeps to its own tabs unless it names `tabs = "all"`, `shown` only suggests where it starts, and the user moves or hides it under Toolbars (amends 0153 and 0157) |
| [0159](0159-plugin-charts-toolbar-axis-and-toolbar-moves.md) | Plugin views draw charts of recent values (`chart`, ABI stays 1), a toolbar's calls name its axis in the zone (`cx.is_column()`), toolbars use the status bar's small text, and moving a toolbar is a layout edit |
| [0160](0160-ci-compiles-each-kind-once-and-tests-the-plugin-feature-where-it-changes-code.md) | CI compiles each kind of build once (lint checks, build and tests), tests `user-plugins` only in the packages that declare it, saves caches from `dev` and `master`, and builds installers only for releases |
| [0161](0161-user-plugins-ship-in-every-build.md) | User plugins ship in every build: the `user-plugins` cargo feature and the compile-out rule are gone, the `[plugins] user_plugins` switch and `--safe-mode` still decide whether a run loads them (supersedes the compile-out part of 0093) |
| [0162](0162-windows-holds-directory-handles-for-strict-local-capabilities.md) | Windows strict local filesystem capabilities hold every ancestor's handle without delete sharing and refuse reparse points, so new v3 chats save on Windows; a failed save names its class (amends 0110; acquisition/publication guarantees superseded by 0165) |
| [0163](0163-windows-agents-start-hidden-with-the-systems-search-path.md) | Windows agents start without a console window, the agent environment matches Windows names without case, and bare commands such as `npx` are also looked for in the usual Node.js locations |
| [0164](0164-chat-history-capacity.md) | Installation history capacity is separate from a single document; larger byte and row ceilings supersede numeric limits in 0022, 0031 and 0142 |
| [0165](0165-windows-ancestry-publication-guards.md) | Windows pins native ancestry, preserves full file identity and guards publication against reparse conversion (supersedes the guarantees in 0162) |
| [0166](0166-settings-pages-can-own-a-bounded-scroll-viewport.md) | Settings pages can request a bounded viewport and own their scrolling |
| [0167](0167-local-listings-project-observed-entry-types.md) | Local listings project the native entry types needed for file rows or directory completion |
| [0168](0168-plugin-views-carry-validation-to-the-renderer.md) | The plugin host hands the renderer an immutable validated view |
| [0169](0169-single-image-previews-reuse-the-inspection-decode.md) | Single image previews reuse the inspection decode under the existing work permit. Display representation amended by [0176](0176-agent-previews-use-bounded-pixels.md). Selection scope amended by [0177](0177-attachment-batches-reuse-one-inspection-decode.md) |
| [0170](0170-code-plugins-can-borrow-storage-for-keyed-reads.md) | Code plugins can borrow storage for keyed reads during one call |
| [0171](0171-container-watches-recover-once-without-waiting.md) | Container watches can immediately recover after a stream break and wait between repeated short streams |
| [0172](0172-runtime-calls-borrow-host-snapshot-data.md) | Runtime calls can borrow the host’s snapshot data |
| [0173](0173-fingerprint-progress-is-addressed-to-the-release-caller.md) | Linux fingerprint progress goes only to the original D-Bus release caller |
| [0174](0174-terminal-paste-waits-without-blocking-the-window.md) | Terminal paste preserves the session's input order while the window remains responsive |
| [0175](0175-remote-walks-skip-link-target-metadata.md) | Remote walks skip link target metadata and preserve browsing resolution |
| [0176](0176-agent-previews-use-bounded-pixels.md) | Agent previews transport bounded pixels across the native display path, amending [0035](0035-injected-image-codecs.md) and [0169](0169-single-image-previews-reuse-the-inspection-decode.md) |
| [0177](0177-attachment-batches-reuse-one-inspection-decode.md) | Attachment batches may reuse the final inspection decode, amending the selection scope of [0169](0169-single-image-previews-reuse-the-inspection-decode.md) |
| [0178](0178-acp-budgets-inbound-and-outbound-lines-separately.md) | ACP reserves outbound line space for the Base64 expansion of an admitted image collection |
| [0179](0179-temporary-workspaces-from-terminal-tabs.md) | Terminal tabs can create session-only folder workspaces; same-host folder edits retain the captured launch (extends 0067) |
| [0180](0180-descriptive-ai-context-is-bound-to-the-original-workspace.md) | Descriptive AI context is bound to the original workspace |
| [0181](0181-sign-in-waits-do-not-spend-connection-deadlines.md) | Human sign-in waits pause connection deadlines; an expired SSH link can be verified and asked anew once |
| [0182](0182-workspace-chat-history.md) | Workspace history can follow General without redirecting terminals (amends 0067 and 0069, confirmation amended by 0187) |
| [0183](0183-agent-composer-preferences.md) | New chats inherit explicit composer choices for their agent (amends 0010) |
| [0184](0184-inline-images-follow-prompt-order.md) | Images keep their place among the words of a prompt in the editor, transcript and agent request |
| [0185](0185-terminal-inline-graphics.md) | Terminal graphics follow grid cells and decode on demand in visible views |
| [0186](0186-main-tab-bar-session-opening.md) | The main tab bar opens sessions through its window’s connection source |
| [0187](0187-empty-workspace-history.md) | Empty workspaces can switch history without destructive consent (amends 0182) |
