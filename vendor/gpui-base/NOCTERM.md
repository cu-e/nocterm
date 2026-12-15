# Nocterm's GPUI Base zoom patch

Multiline inputs refresh their pointer and rectangular-selection affordances
when Alt changes. Other modifier transitions leave the rendered input current.

The input engine exposes its existing synchronous document revision through a
read-only getter. Programmatic value replacement advances it even when Change
events are suppressed. The existing counter wraps at u64::MAX; consumers that
need stale-operation fencing must bind the input instance and reject observed
revision regression. No input state, event timing or edit semantics change.

This vendored fork, including Nocterm's local modifications, is distributed
under Apache-2.0, as declared by its original Cargo manifest. Upstream copyright
notices and LICENSE-APACHE remain in force; the application's PolyForm Perimeter
license does not apply to this copy.

Origin: the crates.io `gpui-base` 0.7.0 source distribution,
[upstream GPUI Kit repository](https://github.com/longbridge/gpui-kit),
commit `0c830f4d257e69fdd17200650533ab4ca9a40cc0`, path `crates/base`.
The published manifest, dependency versions and package version are retained.
This internal Cargo patch is excluded from Nocterm's workspace.

`src/dock/tab_group.rs` and its added `tab_group/zoom.rs` child distinguish
versioned explicit zoom requests from silent dock synchronization. The new
`dock_area/zoom.rs` child reconciles only the latest request from a live cached
group entity. Applying a request never emits another request or changes pending
request revisions. Explicit DockArea commands invalidate pending requests for
all groups and reconcile flags even when the area already has the target state.
This preserves pending cross-group intent while preventing rapid in/out events
from echoing forever and exhausting memory. Actual state changes retain panel
zoomability checks, notifications and deferred panel callbacks.

Regressions in `dock_area/zoom/tests.rs` cover request bursts, cross-group intent,
explicit overrides, removed/replaced groups and callback behavior. Nocterm's
workspace tests also retain the real native header double-click regression.
Remove this patch when upstream offers equivalent safe request reconciliation.

Text selection line boxes test vertical clipping before looking up glyph positions
and allocate space only for the boxes returned to the viewport. Source selection,
copying and hit testing still use their existing text layouts.

Fit-content paragraphs rendered as a single text element carry their trailing
space on the same layout node. The text bounds used for selection exclude the
paragraph gap.

Large non-scrollable documents with text-only paragraphs, including inline
code spans, group their layout leaves into anonymous blocks of 32. This
bounds the temporary child arrays used by each Taffy block pass. The grouped root uses the content wrapper's
width when it is resolved. Paragraph indices, trailing spacing and paint
order still come from the original document. Short documents, virtualized
documents and documents with embedded inline elements use their original
layout path.

Inline text leaves wholly clipped private hitboxes out of the frame's hit
test. Partially visible text keeps its hitbox, and only spans with links
register link-specific handlers. Clipped text remains part of the layout
and selection geometry.

Inline flow wrapping and shaping use the sorted highlights intersecting
each line or fragment. Font-size segmentation is clipped in document byte
coordinates before constructing positioned text, keeping explicit line
breaks, style boundaries and source positions.

The published crate's `src/text/text_view.rs` unit test refers to the omitted
repository root README. `tests/upstream/README.md` preserves that exact file from
the same pinned commit; only the test include path changes. Existing assertions
and all other upstream test fixtures remain unchanged.

`dock_area/mutations.rs` applies the common accepted-edit policy: reorder within
one group preserves zoom; changed splits and cross-group moves invalidate pending
zoom intent and reveal the resulting panes. Explicit area locks still refuse moves.
`TabGroup` and its renderer context now derive locking solely from explicit
constraints, preserving last-visible and collapsed guards while allowing zoomed
tabs to be reordered or grouped.

`dock_area/visibility.rs` keeps native dock trees when hiding and clears zoom only
when that zoom belongs to the dock being closed. Hosts can opt out of the default
closed Bottom strip through `set_closed_bottom_strip_visible`; Nocterm supplies its
own footer control and requests zero extent. Other consumers retain upstream
presentation. Mutation/visibility regressions accompany the original bounded zoom
queue tests.

`dock_area/drag_policy.rs` offers an opt-in permission to drag a region's last tab
when another open region has a visible panel. Nocterm enables it for unified tabs.
The default is unchanged, hidden or closed regions do not grant permission, and
`tab_group/constraints.rs` keeps that drag permission separate from last-visible
close guards and explicit locks. The former zoom-lock test now asserts the requested
zoomed drag/drop behavior; explicit lock and last-visible regressions remain intact.
New-panel registration can target a group directly, avoiding a transient cross-group
move that would otherwise clear zoom when adding into a nonfirst split pane.

`root.rs` draws the window's content view uncached again. Drawing it as a cached view
(patch 0003) moved the focus a click gives away from a text input in the content, so the
input registered no input handler and typed text never reached it; patch 0005 undoes it.

`dock/dock_area.rs` draws each tab group as a cached view, so a change in one group,
such as its active panel's output, draws neither the other groups nor their tab bars.
The area's own change draws all its groups again. `dock/tab_group.rs` observes the
views of the panels it holds through Nocterm's `AnyView::observe` in the vendored
`gpui-pre`, because its tab bar draws every panel's title, including inactive ones.

`ScrollbarHandle::scroll_wheel` separates relative vertical wheel input from
absolute thumb positioning. Its default retains the existing clamped native
handle behavior. The ListState implementation uses GPUI's measured relative
geometry, so ScrollableMask does not map wheel deltas through stale absolute
content-height estimates. Horizontal routing and axis locks keep their existing
behavior. Remove this patch when upstream provides equivalent relative wheel
routing for variable-height lists.

The text input paints single-row rectangular selections with GPUI's solid quad
primitive. Rectangles smaller than a device pixel keep their original path
coverage. Multi-row selection shapes retain the original outline, and token
gaps, masking, clipping and active-window styling use the same selection
ranges. Common text selection can therefore avoid creating the GPU renderer's
full-window path attachments.

Scrollbars keep their visibility curves. Passive exits normally follow the
display callback. Two consecutive samples faster than 15 ms switch the
current exit to paced timer wakeups. At most one fade wake per scrollbar
is pending, with a shorter final interval when needed to reach the initial
deadline. Hover, wheel, track clicks and dragging keep their input path.
The scrollbar keeps interaction state and geometry together and separates
theme resolution, motion and GPUI painting.

Dock last-panel guards stop checking visibility as soon as they encounter
a second visible panel. Hidden panels only affect how far the guard scans.

When a tab group's membership changes, retained view entities keep their
observers. Each new view receives one observer, and departures detach as part
of reconciliation. The subscription table is sized to the current group.

Tab-group reconciliation retains the panel observers when the ordered view
identities match. The group and its render snapshots share that immutable
list for as long as it describes their panels. Active-state delivery prunes
departed panel IDs after membership changes and move handoffs.

Selecting a tab clamps the new index in its group while preserving the
existing edit result. Structural changes still normalize the tree. Panel
lookup stops at the last matching group in layout order, and existence
checks reuse that lookup without collecting panel IDs.

Split resizing updates the existing size vector in place. The same
redistribution, size limits and notifications apply to pointer drags
and programmatic resizing. A zero-distance drag still synchronizes
the measured panel sizes.

Committing split slot sizes updates the target split using the existing
child-count check. The canonical tree shape is preserved by size-only edits.

Button semantic refinements are stored only when supplied, rather than
embedding two empty large style values in each transient button. The first
builder moves its refinement into the owned slot; repeated builders merge
into that slot. The same selected-then-disabled precedence still applies
and unconfigured states add no heap allocation. Remove this patch when
upstream avoids embedding unused button state refinements.

Panel drags carry the originating dock area's entity id. Nested areas share
screen coordinates. Their groups reject a foreign panel before resolving a
split preview or emitting a drop, while drags between regions of one area
keep their existing behavior. Remove this patch when upstream scopes panel
drag feedback and drops to their owning dock.

TextViewState::on_link_hit lets transcript menus and destination previews use
the same inline link ranges, clipping and shaped text as normal link clicks.
It reports pointer motion and mouse-down hits before ancestor event handlers.
Only opted-in states install a press observer. Remove this patch when upstream
exposes equivalent pointer hit testing for rendered links.
