# Nocterm Linux renderer patch

Upstream: gpui-pre-wgpu 0.3.7, Zed revision `1a28cff4b409169bac058bca40dfbfeb7621d19b`.
Crate archive SHA-256: `f0b02657b56b09140ce542f5e4434fb96d9fdaba0fd0035ba7dba13c171ddb9b`.
The archive's license is preserved. Changes are Apache-2.0.

During system font discovery the Cosmic backend excludes COLRv1-only Noto
Color Emoji faces. Swash cannot draw their paint graphs, and matching those
faces prevents fallback to a drawable bitmap font. Explicit family lookup
also keeps Noto Color Emoji available even though it has no Latin ‘m’.

Frame recording binds only nonempty primitive arrays. Each renderer keeps the
last uploaded uniform values with the buffer on its device. Resizing, changing
alpha or text subpixel parameters, and drawing paths after a resize each update
the uniform ranges they use. Replacing GPU resources starts with fresh values.

Path rasterization uses a pixel-aligned scratch region covering visible path
bounds, with one-pixel filtering guards and extents rounded to 64 device pixels
within the viewport. The resolved and multisampled textures are allocated on
first use and reused for regions that fit. Raster and compositing translate
through the same integer origin. Clip and gradient calculations use frame
coordinates, and original path batching and blend order are preserved. Texture
replacement, resize and recovery follow the renderer's existing resource
lifetime.

The native Linux instance buffer starts at 256 KiB, within the device limit.
The existing write path grows it for dense draw lists. Already recorded bindings
keep their earlier buffer alive through submission. Other native targets and
the WebGL texture path keep their original starting capacities.

Texture binding preparation reads atlas page IDs from the three sprite arrays.
The renderer uses the ordered scene batches when recording the draw pass.
WGPU ignores the macOS video-surface primitive and omits its shader, bind group
layout and pipeline during renderer setup.

On Linux, newly allocated polychrome pages use a smaller extent when an image
spans more than half of both standard axes and its padded extent fits within
half the standard page area. The extent includes room for a trailing texel on
each axis for linear filtering. The image bounds and upload payload retain the
original dimensions. Existing page search, device recovery and atlas eviction
continue to manage their resources.

Linux first-window setup and device recovery try the Vulkan backend alone for
adapters that outrank any OpenGL adapter under the existing priority rules.
When this pass cannot configure the surface, setup uses both backends and
the ordinary priority rules. Subsequent windows reuse the selected instance.
Linux draws report failure when device loss is observed during submission or
presentation. If submission lost the device, the renderer releases the acquired
image before the swapchain is dropped. The failed draw lets Wayland schedule
recovery.
Linux tries device recovery immediately. When an attempt fails, all windows on
that device share a retry deadline 350 ms later, checked by the platform's
existing follow-up draws without sleeping on the UI thread. Opening a new
window participates in that same retry policy while the device is lost.
The sprite atlas exposes the same device-loss signal so forced frame requests
advance recovery without rebuilding geometry until a replacement is ready.

Renderer methods are mechanically split into child modules for resources,
pipelines, instances, paths, lifecycle, frame recording and headless rendering.
Cosmic text implementation is split into helpers, platform methods,
constructors and tests. Paragraph separator detection checks ASCII in its byte
pass and consults the Unicode bidi table only for non-ASCII characters. Test fixtures
are exact pinned upstream font bytes, with licenses and provenance in
`test-fixtures/`; they are not application assets. Tests use `wgpu::naga`.

Linux uses the original full renderer by default. Setting
`NOCTERM_EXPERIMENTAL_LINUX_RETAINED_RENDERER=1` explicitly enables the experimental
bounded persistent same-format image at surface creation/replacement. Other
values leave full rendering enabled; there are no per-frame environment reads.
Supported surfaces
must advertise COPY_DST and matching RGBA/BGRA render/copy capabilities.
A partial frame loads the retained target, overwrites its damaged rectangle
without blending, and replays intersecting batches in original order. Reopened
path passes restore the damage scissor. Unchanged frames still acquire, copy,
submit and present the complete image for compositor callbacks.

Atlas uploads are flushed before comparing their content revision; successful
uploads, removals, clearing and recovery invalidate retention. Resize, alpha,
subpixel layout and GPU/surface errors invalidate it too. Scoped validation,
internal and out-of-memory checks validate retained allocation before use;
unsupported capabilities, memory limits or allocation errors use original full
rendering. Unsupported scene coverage or exhausted snapshot budgets also
use original direct full rendering before allocating a retained image. Supported
whole-viewport damage uses the original attachment clear on the retained image.
Each owned retained texture is bounded at 64 MiB in addition to adapter limits;
in-flight GPU commands can retain previously submitted resources until completion.

The original headless full renderer remains the independent pixel oracle.
Unchanged retained presentations encode a texture copy directly. The acquired
surface texture gets a view only when the full renderer needs an attachment.
With `NOCTERM_GPU_TIMING=1`, unchanged retained submissions report a
`copy-only` sample. Its copy interval brackets the GPU texture transfer, and
its scene interval contains only two adjacent timestamp markers.
Repeated presentations of a finalized GPUI window draw list reuse the
already-submitted image before capturing another scene snapshot. Its identity,
atlas revision, viewport, format, alpha, clear color and subpixel layout must
match. A rebuilt frame and standalone scenes use the exact damage comparison.
Linux scroll-copy is not enabled. Other WGPU platforms and Windows retain their
original rendering paths. Actual Linux CPU/UI measurements are required before
shipping; no speedup is claimed by this patch description. The measured V2
same-binary CPU comparison passed the 5% regression budget, but moving scroll
still cost about 3.3–3.8% more CPU per event on the tested Radeon/Vulkan system.
Retention therefore remains opt-in. The common Div scroll-boundary fix remains
active with the default full renderer.

Verification commands for the fork:

```sh
cargo test --manifest-path vendor/gpui-pre-wgpu/Cargo.toml --lib --features test-support --locked \
  --config "patch.crates-io.gpui-pre.path=\"$PWD/vendor/gpui-pre\""
cargo clippy --manifest-path vendor/gpui-pre-wgpu/Cargo.toml --all-targets --features test-support --locked \
  --config "patch.crates-io.gpui-pre.path=\"$PWD/vendor/gpui-pre\"" -- -D warnings
```

The standalone fork lock records its test dependency set separately from the
application lock. The CLI patch selects Nocterm's shared scene damage API without
changing the upstream fork dependency declaration. Shipping builds use the
application lock.

The normalized manifest restores Criterion 0.8.2 with `html_reports`, matching
the [pinned upstream workspace](https://github.com/zed-industries/zed/blob/1a28cff4b409169bac058bca40dfbfeb7621d19b/Cargo.toml).
The packaged `layout_line` benchmark uses the same licensed local font fixtures
as the text tests, so standalone all-target checks do not need an upstream Zed
checkout. These dependencies and fixtures are for tests and benchmarks; the
original `Cargo.toml.orig` remains intact.

Native tests assert whole-image equality against original full rendering,
including alpha, clipping, transformed fallback, path pass scissor restoration,
atlas mutations, target formats, allocation scopes and poisoned presentation
destinations. They complement actual compositor UI/performance runs.
GPU test fixtures share a guard from before native instance creation until after
renderer destruction. Independent concurrent fixture lifetimes reproduced a
Vulkan loader crash in debug-object naming; sharing an instance instead exposed
concurrent GL adapter enumeration errors. The guard keeps these driver lifetimes
exclusive while the default test harness still runs all tests, including shader
and policy checks, in parallel. Each GPU test retains its own instance, device,
queue and error state, and all pixel assertions are unchanged. Shipping renderer
construction and driver settings are unchanged.

Linux captures into a bounded spare snapshot and compares with a per-call exact
record-pair memo. The committed snapshot and spare rotate only after successful
submission with the same atlas revision. Renderer failure, atlas races, lifecycle
invalidation and viewport shape changes release both snapshots and the memo.
Capacity budgets and derived reserved-byte limits live in the shared GPUI damage
module; the original capture/comparison APIs and Windows callers are unchanged.

Linux reuses the submitted primitive storage bindings when the same finalized,
path-free window scene is presented again. A different scene, buffer growth or
a recording failure discards the entry. Each presentation still performs the
full draw and checks the texture atlas bindings.

On the second presentation of an eligible scene, the Linux renderer can retain
up to 64 ordered draw batches and eight texture page IDs with its submitted
instance bindings. Larger draw lists continue to stream. Page IDs identify
which live texture bindings to validate at each presentation.
