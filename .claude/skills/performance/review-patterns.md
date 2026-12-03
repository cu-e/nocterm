# Nocterm performance review patterns

Read the sections relevant to changed execution paths. These are lessons from
measured Nocterm optimization work, not rules that every code path must use
the same implementation. Prefer the simplest adequate change; preserve
behavior, layer ownership and lifetime. Reuse existing benchmark fixtures
rather than inventing duplicate harnesses.

## CPU, algorithms and allocation

**Trace cost multiplication.** A linear scan in a once-per-frame function
becomes expensive when repeated for every row, window, session or event.
Partition/group once, index repeated lookup at the existing owner when useful,
reuse prepared results on unchanged inputs, and check the worst supported
size. Preserve ordering, duplicates, identity, matching semantics and empty
results. Do not trade a small linear scan for an unnecessarily persistent
index. Connections/catalog reconciliation and workspace list projection
benefited from eliminating quadratic/repeated full scans. The cold Hub
mirror and detach fixtures in
[replication tests](../../../crates/connections-store/src/replication/tests/performance.rs)
exercise bulk and steady cases.

**Borrow or move before cloning.** Check what actually needs ownership.
Use slices/iterators/borrowed views, move already-owned values, share immutable
payloads where lifetimes justify it. Filter/select before cloning, format only
what is displayed or copied, avoid decoding/encoding the same JSON/text/image
for each consumer. Count calls and requested bytes, including deep nested
payloads; a cheap Arc clone is not a deep String/Vec clone. Avoid retaining a
huge source buffer just to save a tiny copy. If a payload can be locally
reused, bound the scratch capacity and lifecycle. Do not cache secrets.

**Skip work proven unnecessary, not merely unlikely.** Use an exact no-op
test or a necessary condition that cannot exclude a legitimate result.
Maintain Unicode, segmentation, error, boundary and ordering semantics.
The [redaction fixture](../../../crates/ai/src/redact.rs) measures ordinary,
sparse and dense matches and verifies the complete output. Reusing capture
storage and skipping provably irrelevant text reduced work without changing
the policy. This is not permission to weaken validation or security checks.
For specialized fast paths, characterize the fallback as well as the fast
case and compare against the actual previous behavior.

## Rendering and GPU

- Prepare stable model projections on source/query changes, consume them
  during render; virtualize large lists using existing ListState/viewport
  facilities. Render visible rows and bounded overscan, not every row.
  Check variable heights, scroll anchors, focus/keyboard traversal,
  accessibility, selection, filtering and action identity. The
  [workspace fixture](../../../crates/projects/src/tests/library.rs) measures
  large scroll and search with behavior assertions.
- Keep semantic state changes separate from focus, hover, animation and
  geometry. A cursor blink or unchanged status must not rebuild a whole
  transcript/catalog; an actual change must still invalidate the view.
  Reuse stable identities rather than creating replacement entities and
  subscriptions on redraw. Disable invisible animation only when its
  lifecycle and visible behavior allow it. Do not reduce the refresh rate
  or change animation duration merely to improve CPU numbers.
- Check for repeated text shaping/parsing, unused decoration geometry,
  unnecessary image decode/resizing, texture uploads, buffers, layout
  passes, hitboxes or scene copies. Preserve font/theme/scale, wrapping,
  clipping, bidi, scroll and input behavior. Bound any reused buffer or
  GPU resource by actual cost and dispose when its owner ends.
- Measure process/main-thread CPU, draw/submission work, actual device
  graphics work and memory (including VRAM/GTT), plus operation-to-next
  buffer latency. Samples from GPU timestamp queries describe the measured
  encoder interval, not every GPU operation or input-to-photon.
  A faster FPS counter with higher unnecessary work is not an optimization;
  a lower FPS cap is not evidence of fewer operations for equivalent work.

## State, notifications and idle work

- Compare the relevant immutable snapshot/section or revision, not a full
  unrelated document. Reuse unchanged results and suppress only equivalent
  observable publications. Avoid rebuilding every consumer for one changed
  row; retain identities and notify the exact affected owner. The
  [settings tests](../../../crates/settings/src/store/tests.rs) measure
  registered/snapshot costs; [layout publications](../../../crates/workspace/src/workspace/layout_switch_tests.rs)
  exercise multi-window composition.
- Review callbacks for captured large data and stale references. Use narrow
  IDs or shared immutable snapshots when safe; retain checked expected
  records or revisions where needed for mutations. Freshness/authorization
  remains with its original authoritative owner.
- One source can feed multiple active subscribers when semantics permit.
  Stop polling, refresh timers and detached work when interest disappears;
  bound necessary independent services. Verify both hidden/idle and active
  states, and behavior after cancel/reopen. The Linux
  [vault idle test](../../../crates/vault-store/tests/worker_idle.rs)
  samples the worker's CPU time and context switches, not elapsed sleep
  time. The [plugin-view handoff fixture](../../../crates/plugin-view/src/tests/performance.rs)
  compares changed and equal views.

## I/O, transport and background work

- Count actual syscalls/metadata reads, RPCs, started processes, full-file
  writes and user-visible round trips. Request only needed metadata/payload
  and use existing projection/streaming ports. Prefer batching/pipelining
  where ordering and error semantics permit, with bounded byte and request
  budgets, backpressure and fair admission. Large transfers should not
  starve terminal echo, input or discovery.
- Preserve durability and mutation semantics. A memory-only mirror is not
  equivalent to a durable store; do not batch away required acknowledgements,
  fsync or checked revisions to make a synthetic benchmark faster.
- Do not hold foreground/shared-state locks while doing expensive encoding,
  filesystem, network or process I/O. Stage data through existing owners,
  cancel obsolete work, validate the current scope before publication and
  dispose of late results. Moving work to a background task does not remove
  CPU, memory or scheduling cost.
- Test latency with real isolated local services where feasible, with
  controlled delay and exact payload/operation outcomes. Measure both bulk
  throughput and interactive latency under concurrent load. The
  [SSH performance fixtures](../../../crates/ssh/tests/cases/performance.rs)
  include controlled-latency SFTP and terminal echo. Never target real
  accounts or servers without authorization.

## Memory and lifetime

Distinguish requested allocation traffic, successful allocation calls,
peak RSS, PSS/anonymous PSS, retained heap, mapped/shared pages and GPU
residency. They answer different questions. Account for data growth across
windows, sessions, history, scrollback, plugin instances, observers and
decoded images. An optimization can reduce allocation traffic while keeping
resident memory unchanged or increasing retained buffers; measure the
tradeoff. Check teardown and repeated open/close and large-to-small changes.
The [VT selection fixtures](../../../crates/vt/tests/selection_cost.rs)
check history sizes/widths and exact copied content rather than assuming
that shorter retained text implies lower memory.

## Choose defensible measurements

1. Name the operation, owner, input shape and exact completion boundary;
   measure frequency × work and the caller-visible output. A producer
   finishing does not prove its consumer, rendering or durable write finished.
2. Use optimized/release builds with comparable settings, workload, input
   count, size, display cadence, device/backend and initial state. Compare
   old/new in repeated alternating runs (ABBA when appropriate), separate
   cold/warm/unchanged/changed paths. Report p50/p95 or distributions for
   latency, and absolute work per operation/interval. Short microbenchmarks
   need enough repetitions and realistic controls to reveal regressions.
3. Pick counters for the cost under investigation: CPU scheduled time,
   instructions/cycles, allocation count/requested bytes, memory residency,
   GPU work, calls/bytes/I/O or latency. Use separate profiling lanes where
   tracing, sampling, allocation interception or GPU queries perturb timing.
   Identify scope: app, thread, whole process tree or server. Single-core
   pinning is a stress/control for concurrent workloads, not multicore
   latency; do not confuse wrapper or child measurements with app-only cost.
4. Verify the same complete output and visible behavior (exact buffers,
   render/crop comparisons excluding only explained dynamic regions,
   selection/focus and cancellation). Check that the intended fixture
   actually executed and did not skip due to an unavailable service.
5. Reuse the repository's [performance harness](../../../scripts/perf/README.md)
   and existing manual fixtures. Isolate user data, processes, profiles and
   compositor; do not alter the installed application or user's display.
   If only a virtual compositor or partial platform is available, identify
   that limitation. Do not claim physical scanout, other OS/device, or
   real-world WAN results from the isolated test.

For automated regression gates, prefer deterministic assertions about
observable operation counts, byte/queue budgets, unchanged publications,
exact output and lifecycle. Manual performance fixtures may report timing
and counters; avoid fragile wall-clock thresholds in ordinary CI. Record
actual evidence and regression tradeoffs, not a universal speedup.
