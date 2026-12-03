# Nocterm GPUI patch

This directory vendors the released crates.io `gpui-pre` 0.3.7 archive, whose
SHA-256 checksum is
`0e87a42bb37c7cb4e76dd1ac0ce88851e46e976e0373a47ab3e0757abffee54d`.
Its manifest identifies the upstream Zed revision as
`1a28cff4b409169bac058bca40dfbfeb7621d19b` (`gpui` 0.2.2).
The upstream normalized and original manifests, build script, resources, examples,
tests, documentation, and `LICENSE-APACHE` are retained from that archive.
The normalized manifest additionally registers the Nocterm scroll integration test.
The root Cargo manifest patches `gpui-pre` to this directory and excludes it
from the Nocterm workspace. Cargo regenerated the lock graph for the local
patches, unifying several compatible dependency edges onto versions already
present in the lockfile; no library package versions were upgraded. The
Cargo-generated graph is retained and verified with `--locked` builds.

Window scenes record compact primitive indices for cached and deferred paint.
The typed draw arrays own the primitive data. A stable sort keeps the renderer's
batch order and records changed positions for replay. Standalone scenes retain
their original replay behavior when callers edit their public arrays.
The window draw list gets a fresh presentation identity at finalization.
Rebuilding a frame clears that identity. Retained renderers can use it to
recognize subsequent presentations of the same immutable window draw list.

The window layout engine owns its measurement closures for one frame. Taffy
keeps only indices in its context slots, so clearing the layout also releases
the text, styles, and other data captured by those closures.

`StyledText::request_layout_with_style` lets an enclosing element supply its
layout style while using the ordinary text measurement. Enclosing elements pass
the text's content bounds to prepaint when applying padding.

Keyed element state looks up the current path and state type by reference
and takes the existing owned key on a hit. A miss still records the complete
owned path. Both frames keep the same ownership and retention rules.

`is_view_rendered` in `src/gpui.rs` looks up an entity in the latest frame's
dispatch tree. Terminal output uses it to distinguish a grid in the frame
from a background terminal whose metadata was read by the tab strip. The
lookup uses the existing tree, including cached subtrees, and stores no state.

`Entity::read_untracked` borrows an entity without adding the rendering window
as its dependent or changing the current-window lookup. Agent history uses it
for chats from other windows, which it already observes through its coalesced
history updates. Ordinary entity reads still track their dependencies.

`App::record_entities_accessed` updates notification routing for entities that entered
or left the frame. A window that still reads an entity keeps the same invalidator even
when it is shared with another window. The most recently drawn window is recorded for
every accessed entity, preserving `App::with_window` routing.

Animated images keep one cancellable wake in their element state for the next
encoded frame delay. Playback follows the frame timeline across other redraws
and pauses in inactive windows or with reduced motion. Overdue and zero-delay
frames continue on the display frame loop.

The input-presentation policy changes `src/window.rs` and adds
`src/window/input_presentation.rs`. Windows windows cache the
adapter's `is_software_emulated` classification when created and refresh it on
forced frames, which include device recovery. Driver queries never run on every
normal frame. A known software adapter skips the optional high-rate-input
presentation tail for unchanged scenes: WARP redraws those scenes on the CPU,
and the display-underclocking workaround offers no benefit there. The same
policy governs whether recent input bypasses the inactive-window frame limit.
Hardware and unknown adapters, and other platforms, can still keep presenting
after a burst of input. The rate tracker counts key presses (including repeats)
and continues to count pointer and wheel events that invalidate the window.
Key releases and native modifier-state changes retain their normal dispatch and
redraw. The optional presentation tail counts a shortcut as one press even when
the platform reports the held and released modifier separately.
Only the six most recent qualifying timestamps are retained per window.

Required and explicit presentations remain honored. Dirty and forced frames
still draw and present when their device is available. While Linux WGPU
reports device loss, a forced frame drives native recovery and leaves the
dirty scene for the first usable device. Next-frame callbacks, animation invalidation, platform
wakeups, and frame scheduling are unchanged. This patch does not rate-limit
terminal updates or disable actual animation frames.

Pure regression tests cover input bursts, adapter policies, explicit
presentation requests, and changes of renderer classification after recovery.
Run them without a graphics session:

```sh
cargo test --locked --manifest-path vendor/gpui-pre/Cargo.toml \
  --features test-support --lib window::input_presentation
```

## Retained scene damage

The scene batch iterator finds the next stream and its nearest competitor in
one pass. The paint-order key and atlas boundaries used by platform renderers
stay the same.

`src/scene/damage.rs` exposes an owned `SceneSnapshot` and conservative
`SceneDamage` results for platform renderers. Snapshots compare exact primitive
fields in actual renderer order within 64-pixel tiles. Records are stored once;
tiles contain indices. Order numbers and path IDs are normalized, while path
batch boundaries and individual-versus-spanning intermediate copies remain
part of the signature. No raw byte comparisons or probabilistic hashes are
used. The scene primitive types gain additive `PartialEq` implementations.

Coverage includes content masks, fractional-pixel antialiasing guards, the
Windows shader's three-blur-radius drop shadow extent, and inset shadow element
bounds. Nonidentity glyph transforms, external surfaces, nonfinite values,
viewport changes, or bounded storage limits request full rendering. Batch
intersection uses individual path coverage for same-order paths and spanning
coverage for mixed-order intermediate copies. Platform renderers remain
responsible for invalidating retained pixels when atlas contents, device state,
or other renderer state changes.

Regression tests cover equality, local insertions and deletions, ordering,
clips, transparency, shadows, fractional edges, path vertices/copy semantics,
and conservative fallbacks. The packaged upstream GPUI library unit tests refer
to fonts absent from the crates.io archive. A workspace integration adapter
therefore runs these same cases against the public production API:

```sh
cargo test -p nocterm-terminal --test scene_damage
```

## Verified vertical scroll reuse

`src/scene/damage/scroll.rs` adds the optional `SceneScrollPlan` API separately
from ordinary tile damage. A bounded search matches up to four large, unchanged,
opaque rectangular backdrops and up to eight integer vertical shifts inferred
from matching glyph atlas tiles, horizontal geometry and colors. Up to 128 current
anchors query an exact identity index over up to 16,384 previous visible glyphs;
source search covers rows beyond the first dense text row, and total matches are
capped at 262,144. Proof compares
ordered primitive contributions on each destination scanline with the previous
source scanline. Equivalent backdrop candidates are deduplicated by region and color and pair
the deepest matching opaque layer in each scene, so hidden earlier unsupported
layers cannot block reuse or consume all candidate slots. The backdrop hides
every earlier layer. Flat solid quads have
uniform pixel color over their exact integer clipped horizontal spans; glyphs
must match type, atlas tile, color, identity transform, size and horizontal
position, with precisely translated integer Y positions. Supported glyph bounds
must be fully contained by their masks and by an at-most-8192-pixel viewport so
clipping cannot change interpolated atlas coordinates or rasterizer phase.

Fractional opaque flat backdrops use only a one-pixel-guarded integer interior;
antialiasing fringes and clip boundaries remain ordinary damage. Every fractional
quad after the backdrop rejects its full conservative coverage.

Fractional, clipped or transformed glyphs, rounded/bordered/non-solid quads,
shadows, paths, underlines and color sprites reject affected scanlines. Unknown
coverage rejects the candidate. Up to512 conservative coverage intervals from
tall unsupported edge decorations in both scenes may crop the horizontal copy
interior, retaining at least half its original width; cropped columns remain
ordinary damage. This avoids a one-pixel parent-border AA guard rejecting every
pane scanline without changing supported shader rules. Supported-row counts and
maximum translated overlap prune candidates that cannot meet the reuse threshold
or improve an existing plan. Unsupported rows never allocate further glyph
reference lists; original reference-budget accounting remains unchanged. Only
equal rows may be copied; all remaining
rows and ordinary damage outside the region must be replayed. Comparisons use
exact fields rather than hash equality or a terminal-specific heuristic.
Backdrop search, candidate shifts, scanline references and copy/replay strips
are capped; insufficient reuse or exhausted limits retain ordinary damage.
The renderer must additionally enforce unchanged atlas contents, appearance,
viewport and device resources.

The separate integration suite avoids upstream test-only font assets:

```sh
cargo test -p gpui-pre --test nocterm_scroll
```

Generic Div wheel input clamps the proposed offset before comparing it with the
current drawable offset and notifying. Prepaint and input share the same full
element bounds, device-snapped padding and two-decimal scroll limit. Fitting
content and scroll boundaries avoid transient invalidation; event propagation,
axis routing and precise-gesture filtering remain unchanged. The scrolling
methods are extracted into `elements/div/scrolling.rs` and tests assert raw
offsets and window invalidation immediately after dispatch, before prepaint.
Upstream SVG font test fixtures are exact pinned bytes under `test-fixtures/`,
with original licenses and provenance; production font loading is unchanged.
Spring elements read the executor clock, matching scheduled animation frames and
deterministic test clock advancement; production executors retain their normal
monotonic clock.

Linux opts into `ReusableSceneSnapshot` and `SceneComparisonMemo`; classic
`SceneSnapshot::capture` and `damage_since` remain unchanged. Two snapshots reuse
outer record/tile storage and tile-index vectors. Actual capacities are bounded
per snapshot at 50,000 records, 65,536 tiles and 500,000 tile references; nested
path/vertex capacities use the existing 50,000/500,000 limits. The memo is bounded
at 50,000 entries and resets before each comparison. Each entry remembers only
the last old record index and its exact equality result, including false results.
Viewport shape changes or capacity failure release storage. Reserved-byte limits
derive from these capacities and Rust type sizes, including both snapshots and
the memo; storage cannot grow indefinitely as content moves between tiles.

Nested view caching changes `src/view.rs`, `src/window.rs` and
`src/text_system/line_layout.rs`. Upstream draws every cached view nested in a cached
view that draws again, so one notified view redraws all cached views under each of its
cached ancestors. Here a cached view drawn again keeps the window's refresh state, and
the cached views nested in it are reused unless they, a view inside them or the
window's refresh asks for a draw. Each cached view records the cached views prepainted
inside it. When it is reused, its output is copied whole without visiting them, and
their recorded prepaint and paint ranges move by the distance the copy moved. A cached
view is reused only if the draw before painted it, so a range from an older frame is
never replayed. A view still draws again when it is notified, when a view inside it is
notified, when its bounds, content mask or text style change, or on a window refresh,
which focus, activation and theme changes request. Reading another entity while
rendering does not redraw a cached view, as upstream. The regression test
`nested_cached_views_survive_their_ancestors_reuse` covers reuse after a copied frame
and input on the moved output.

Content-sized caching adds `cached_to_content` to `Entity` and `AnyView` in
`src/view.rs`. Upstream lays a cached view out from its style alone, so a view whose
size follows its content (a composer that grows with its text, a status-bar widget)
cannot be cached. A view cached to its content lays its content out, as an uncached
view does, whenever it draws again; a frame that reuses it lays it out at its style
with the size its content last took along the axes the style leaves auto. The cache
keeps entity dependencies from layout and prepaint, so notifications from uncached
children can invalidate reused output. A bounds change that makes the content
outgrow a reused size lays the content out again the next frame.
`AnyView::observe` calls back on the notifications of a view
held without its type, for an owner that draws part of it from a cached view of its
own. The regression test `views_cached_to_content_keep_their_contents_size` covers
the measured size, its reuse and a notified size change. The public regression
`a_child_can_resize_a_content_cached_view_after_repeated_reuse` verifies that
unrelated parent updates reuse the widget and a child notification resizes it.

## Virtual list height estimates

Nocterm preserves `ListItem::size_hint()` when a new viewport width invalidates
measured rows in `src/elements/list.rs`. The rows remain `Unmeasured`, so visible
content is laid out at the actual new width; the previous size is only an estimate
for scroll extent, matching explicit `remeasure_items` behavior. Initial uniform
hints now survive the first prepaint, and native wheel jumps can reach unseen rows
without eagerly constructing the whole list. The public integration regression
`nocterm_list_estimates` covers first paint, a width change and bounded row rendering.

## Relative wheel geometry

`src/elements/list/wheel.rs` resolves relative wheel movement through actual row
measurements. Measured spans still use logarithmic sum-tree seeks. Missing or
invalidated heights are measured during prepaint, with at most 128 additional
crossed-row measurements per pass; a scalar remainder schedules the next frame.
The normal visible/overdraw layout has its existing independent work, including
its existing handling of zero-height rows. A wheel step into a row that grew
outside the viewport enters from the approached edge, rather than jumping over
new content using a stale height hint. Explicit uniform-height hints retain their
existing approximate jump policy. Absolute scrollbar positioning remains separate.
Reset, explicit navigation, a thumb grab and removal of the anchored row discard
the pending wheel remainder. Tail following waits for the remainder to finish;
Bottom alignment retains its pinned-end semantics. Native events and the
`scroll_wheel_pixels` API used by toolkit masks share this geometry.
Application-level GUI regressions in `nocterm-agent` exercise cold history,
offscreen growth, width changes, direction reversals, nested tool sections,
continuation/idle frames and positioning cancellation through the public API.

## Skip empty text background passes

The text renderer returns before traversing glyphs and inserting a scene layer
when no decoration run has a background color. Colored runs still follow the
existing wrap, clip, and overlay order. The standalone test module exercises
plain and colored lines, overlapping quads, and a highlighted range that wraps.

```sh
cargo test --locked --manifest-path vendor/gpui-pre/Cargo.toml \
  --features test-support --lib nocterm_background_tests
cargo test --locked --manifest-path vendor/gpui-pre/Cargo.toml \
  --features test-support --lib measure_plain_and_colored_line_backgrounds \
  -- --ignored --nocapture
```

## Shared redraw deadlines for paced repeats

Repeating animations with the same redraw interval choose their next wake on a
shared executor clock. Each running element keeps at most one pending wake. If
another animation draws the element at or after that deadline, the draw cancels
its old wake. Removing the element or enabling reduced motion also drops its
wake. Timing the redraw on the shared clock leaves each animation's existing
phase and easing independent. One-shot animations keep a relative interval.

## Decoration storage for physical text lines

Window text shaping reserves one decoration slot when the first input run
covers the physical line. Empty lines reserve no decoration storage. Lines
crossing input runs keep the multi-style reserve. These choices leave run
merging, wrapping, font lookup and painting in their existing order.

## Keyboard dispatch while restoring the Linux graphics device

Views can notify observers and request paint for changes that preserve the
rendered input tree. While the sprite atlas reports device loss, keyboard
dispatch can use that tree without drawing the dirty scene. A normal
invalidation or window refresh still rebuilds the tree before dispatch uses
it. The dirty scene remains pending for the next frame.

The focused regression test counts view renders and keyboard deliveries
during paint-only updates, a routing change, and recovery.

Each frame records keyboard focus handles in paint order and sorts their tab
paths once after paint, including operations replayed by cached views. The two
window frames retain their vector and map capacity across reuse. Tab traversal
uses the latest painted position of a focus handle, keeping group paths, paint
order for ties, forward and backward wrapping and disabled-stop filtering.

## Layout coordinate cache

The layout engine keeps a single frame-local entry for each resolved node:
its snapped bounds and unrounded absolute outer origin. Descendant queries
reuse the parent's entry directly rather than looking it up in a second map.
Recomputing a subtree invalidates the same entries using Taffy's borrowed
child iterator, without cloning each node's children. The existing pixel
snapping arithmetic, layout identities and frame cleanup are unchanged.
The public layout fixture covers repeated layout at changed widths, negative
fractional origins and fractional display scales.

Text measurement obtains a pooled line wrapper only when the actual
truncation algorithm needs it. Ordinary and wrapped text, and text that
already fits in the offered width, avoid locking and moving the glyph-width
cache out of and back into the pool. Width checks and glyph shaping retain
the existing rules. The measurement fixture covers both bypassed and
actual truncation paths, including Unicode and fractional display scales.
