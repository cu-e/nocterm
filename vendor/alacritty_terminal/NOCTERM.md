# Nocterm's Alacritty terminal patch

This vendored fork, including Nocterm's local modifications, is distributed
under Apache-2.0, as declared in its Cargo manifest. The application's
PolyForm Perimeter license does not apply to this copy. Upstream copyright
notices and license terms remain in force.

Origin: the crates.io `alacritty_terminal` 0.26.0 source distribution,
[upstream repository](https://github.com/alacritty/alacritty). Original copyright
headers and [Apache-2.0 license](LICENSE-APACHE) are retained. The internal unit
tests remain intact; Nocterm's additional coverage lives beside the modified
engine methods and in `crates/vt/src/emulator.rs`. This is an internal Cargo patch,
not a new published terminal library.

`src/grid/mod.rs`, `src/grid/storage.rs`, `src/grid/resize.rs`, `src/grid/row.rs`,
`src/term/cell.rs`, `src/term/mod.rs`,
`src/term/keyboard.rs`, `src/term/selection_text.rs` and `src/tty/unix.rs` differ from the
distribution's library sources. The Unix shell-user lookup uses equivalent `?`
error propagation to satisfy current Clippy without changing environment-variable
fallback behavior. Cargo uses the original normalized package dependencies.
The upstream 46 MiB reference-recording fixtures and their integration target
are omitted from this minimal source copy. Upstream's full reference suite can
be run from its complete source distribution; it is not claimed as part of
Nocterm's verification.

## Behavior and memory

Selection availability uses the same character traversal as clipboard
extraction. It stops as soon as the copied text would be nonempty and
allocates no text buffer. Regular copying appends directly into its result
without assembling intermediate strings for each row.
Consumers can request a prefix bounded by Unicode scalars using the same
character traversal and final newline rules.

Metadata is disabled by default. `Term::set_output_timestamp_ms` opts in and
supplies the host's observation time. Nocterm calls it when feeding the parser.
The resulting `LogicalLine` records a monotonic number and the first output time
in Unix milliseconds. Soft wraps share the number and time; normal line feeds
allocate a new number on output, including explicitly empty lines. Alternate
screen output does not allocate normal-screen numbers. CR and row-local
EL/ECH/ICH/DCH editing retain the line's identity. Screen erasure/reset drops
cleared metadata; remaining history is never renumbered.

Metadata travels with cells during scrolling, insertion/deletion and resize
reflow. It lives inside the existing `CellExtra`, preserving the upstream
24-byte Cell size bound. Attribute reset operations preserve lineage while
removing hyperlink/underline data. A bounded, one-entry cache shares the same
`Arc<CellExtra>` between ordinary characters of a logical line and attribute
template; it does not retain an unbounded map of old lines. The scrollback limit
still bounds retained cells and metadata. Marked output blanks count as occupied
for resize, so explicit blank lines are preserved. A row with zero occupied
cells has no lineage to look up. The existing row occupancy bookkeeping lets
the first write on such a row skip scanning the cells. Without opt-in, upstream
cell emptiness and terminal behavior are unchanged.

Column reflow transfers cells directly between adjacent rows when widening.
When narrowing, the row drops empty trailing cells before allocating space for
the cells that wrap. A short suffix at the end of a logical line can reserve
room for its new row up front. As narrowing visits rows from oldest to newest,
the temporary buffer discards rows as soon as they exceed the scrollback limit.
Wide character spacers and the occupied range follow the same reflow rules.

Scrollback starts with a batch of at most 16 initialized rows and increases
the batch as history fills, up to the existing 1,000-row growth ceiling. The
history-growth path also caps each batch at the remaining configured capacity.
Rows retain their existing ring order and remain immediately usable after a
rotation. Resize keeps using spare rows from the same ring.

Untrusted output cannot grow one cell's combining-character vector indefinitely:
the engine retains at most 64 zero-width scalars per cell and ignores further
marks until that cell is replaced or cleared. This limit applies before
copy-on-write, including cells in scrollback, selection and snapshot generation;
normal combining clusters, wide-character placement and hidden attributes retain
their original behavior.

Retained titles are limited to 4,096 UTF-8 bytes before publication or copying.
An oversized title leaves the previous title intact; the existing 4,096-entry
title-stack limit therefore bounds retained title text to 16 MiB. Hyperlink URIs
are limited to 4,096 bytes and explicit IDs to 1,024 bytes before creating shared
cell metadata. Oversized links clear the current association, preserving links
already attached to earlier cells. Limits reject entire strings rather than
cutting UTF-8 characters. The VT adapter independently bounds incoming OSC data
to 1 MiB before the upstream parser allocates its OSC payload buffer.

The VT adapter exports metadata separately from the terminal text. Rendering
uses UTC `HH:MM:SS`, with this machine's clock; it does not interpret network
chunks as lines or use the remote host's clock. The gutter stays outside the
PTY grid, clipboard text and selection, and is hidden in alternate screen.

## Negotiated keyboard state

Nocterm enables the existing VTE kitty keyboard handlers and maintains effective
flags separately from the bounded saved-state stack for each screen. Direct
replace/union/difference operations, queries and screen swaps use the effective
state. Nested pops restore saved flags; a pop that empties the stack resets all
flags, as required by the kitty protocol. Overflow evicts the oldest keyboard
entry from the keyboard stack, correcting the upstream title-stack removal that
could panic after 4096 pushes. Keyboard helpers live in `term/keyboard.rs`.
A negotiation epoch changes on accepted keyboard operations, screen transitions
and reset, even when the final flags are unchanged. Ordinary text and state
queries leave it unchanged, allowing the host to invalidate held keys precisely.

The existing VTE modifyOtherKeys handlers retain levels 0–2 and answer queries
with `CSI >4;level m`. This xterm resource is shared across screens. RIS and
changing kitty support clear negotiated state. Input encoding remains in
`nocterm-vt`; this fork does not infer application names or inject key sequences
into rendered output. The GPUI adapter uses only available logical/shifted key
metadata and never invents physical layout, keypad or modifier handedness.

## Searchable grid changes

The grid records mutable cell access and operations that change their coordinates,
including buffer switches, scrollback eviction and reflow. The emulator consumes
this flag after parsing so cursor movement and protocol replies preserve active
search work. Review direct grid storage writes when updating the fork.
Top-origin upward scrolling also counts the rotation of retained history,
independently of viewport offset and history size.
`Row::occupied_end` exposes the existing dirty bound. For terminal cells the
untouched suffix has blank text and no line metadata, regardless of background.
Readers that preserve soft-wrap spacing still use the physical row width.
Clipboard extraction uses the dirty bound when finding the last text cell
on an unwrapped row, so increasing terminal width only adds work for cells
that were actually modified.
The term separately versions actual palette overrides so the host can invalidate
paint after color changes without comparing every slot.

## Verification and updates

```sh
cargo test --manifest-path vendor/alacritty_terminal/Cargo.toml --lib
cargo test -p nocterm-vt -p nocterm-terminal
cargo clippy -p nocterm-vt -p nocterm-terminal --all-targets -- -D warnings
```

When updating Alacritty, compare this directory with the new published library,
review every metadata hook against its character-writing, row-editing, clearing
and resize paths, then rerun both suites. Keep the upstream cell-size cap and
other unit assertions intact. Do not replace the cell lineage with a parallel
snapshot line counter: snapshots cannot distinguish wraps, redraws or reflow.

Nocterm can place an opaque row marker in a cell's optional extra storage.
It survives scrolling and reflow, disappears on reset or replacement, and
has no text or serialized representation. The host owns all image data.
Remove this patch when upstream exposes equivalent grid-attached markers.
