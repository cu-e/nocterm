# Foundation layer

Part of the [architecture overview](../ARCHITECTURE.md).

Foundation crates depend only on each other and on no GUI:
`nocterm-core`, `nocterm-settings` and `nocterm-design`.

## Paths, persistence and settings

`nocterm-core` provides paths, private file creation, staged atomic publication and
comment-preserving TOML persistence. `fs::create_private` refuses existing paths,
including symlinks; `fs::write_private_atomic` replaces the final path using a
private synced staging file. Owners with revision or cancellation checks stage an
`AtomicPublication`, validate while retaining their lock, then publish. SSH trust
replacement preserves explicitly supplied original permissions. Parent directories
must be trusted; these helpers do not pin ancestors against mutation. Publication
commits at rename; a later directory-sync failure is best effort and cannot report
an already-published snapshot as rejected. TOML saves intentionally resolve existing
configuration symlinks, while private data and backups replace their final symlink.
PersistError retains owned boxed TOML parse/serialization errors; standard source
traversal exposes the original concrete codec error directly. Serialization refusal
leaves the previous configuration untouched, including comment-preserving saves.
See [private file publication](../adr/0015-private-file-publication.md).
`persist::RevisionedFile` retains observed top-level table fingerprints and coordinates
configuration publication with a persistent sibling OS lock. Settings compare owned tables;
profiles compare the whole document. External changes return a typed conflict and preserve
the newer file. Unknown settings tables retain their current formatting and values. Saving
leaves those parsed tables untouched and retains their freshly checked fingerprints. This
coordinates Nocterm writers; a non-cooperating editor can still race the final rename.
See [ADR0137](../adr/0137-observed-configuration-publication.md).
`AtomicPublication::publish_new` instead refuses every existing destination and
returns the published descriptor. Its no-clobber commit does not prove single-link
privacy or directory durability: a tempfile fallback may retain a staging hard
link. Private-key owners validate the actual descriptor with
`fs::require_private_regular` and confirm their held parent's durability before
announcing readiness. A postcommit refusal retains the existing identity.
`fs::open_private_regular` reuses the no-follow regular-file opener and checks
the actual inode's effective UID, single link and exact0400/0600 Unix permissions.
Unsupported platforms refuse before opening. It returns a handle without reading
secrets; the adapter supplies its fixed zeroizing buffer and bounded read loop.
These stricter helpers do not change ordinary file readers or pin ancestry.
`nocterm-core::clock` holds the wall-clock contract: `WallClock::now` returns a
`WallTime` (UTC seconds and the local offset) that does only integer arithmetic for the
local time of day and calendar date, so the layer has no time-zone library. `FixedClock` is behind
`test-support`. See [ADR 0088](../adr/0088-wall-clock-contract-and-the-clock-plugin.md).
`nocterm-settings` owns the settings mechanism, not their schema: the
`SettingsSection` trait, a document that reads each top-level table on its own
(a broken table falls back to its defaults and is reported, the others keep
working, and saving leaves it untouched) and the file. Each section lives with
the crate that uses it: `[ssh]`, `[local]` and `[logging]` in `nocterm-session`,
`[appearance]` and `[terminal]` in `nocterm-ui`, `[ai]` in `nocterm-ai`,
`[monitor]` in `nocterm-monitor-ui`, `[explorer]` in `nocterm-files` and
`[vault]` in `nocterm-vault-ui`. Owners register their sections at startup and
read them with `cx.setting::<S>()`; `cargo xtask architecture` fails if the
settings reference does not list a section.
Document copies share immutable original tables and registered section values;
an edit copies only its own typed section before sanitizing and replacing it.
Semantic comparison and broken-table ownership remain value-based. Immutable
diagnostic projections are shared by value-only edits and rebuilt after section
registration or repair of a broken table.

`nocterm-core::bounded_io` supplies in-memory counting and byte-buffer writers with
caller-supplied caps. Refused writes preserve the accepted prefix; consumers own
codec errors, envelope versions and product memory budgets.

## Design tokens

`nocterm-design` owns typed visual tokens and theme overrides. Resize widths and their
minimum/maximum bounds form shared pure data groups; terminal ANSI colors form normal
and bright eight-color banks. Their serialized token keys and generated schema remain
flat and retain the existing optional overrides and unknown-token rejection. These foundation
crates have no UI or transport dependencies. TokenError preserves its owned boxed
TOML parser and exposes that concrete error directly through standard source
traversal; semantic invalid-token diagnostics have no native source.

## Shared concrete error causes

`nocterm-core::SharedError<E>` retains one immutable Arc of a concrete error.
Its manual Clone shares that allocation without requiring E to implement Clone.
SharedCause erases the static type while preserving immutable downcasts. Both
holders expose the original error as their next `Error::source()` frame, followed
by that error's own causes; Display delegates to the original error. They perform
no I/O, serialization or text conversion and expose no mutable access.

Store's Edit and Backend causes use SharedCause, preserving semantic checked-edit
conversion and backend diagnostics. AI's ImageCodecCause is an alias of the same
holder. Joined keeps its primary StoreError in a typed shared holder and its secondary
failure as a separately inspectable diagnostic; the linear source chain follows
only the original primary failure. Other existing Arc source boundaries retain
their current representation.
See [ADR0046](../adr/0046-shared-concrete-error-causes.md).
