---
name: performance
description: Review performance of every coherent runtime-code change before commit. Trace execution frequency, CPU/GPU work, allocations, memory, latency, I/O and resource lifetime; prevent measured Nocterm regressions. Use relevant profiling and behavior evidence for hot paths; routine edits do not require a benchmark suite.
user-invocable: false
---

# Runtime cost and rendering

AGENTS.md's Performance rule applies. Use this procedure both when designing
runtime code and after writing it: the post-change review is mandatory before
a local commit. Keep findings in the existing design review/compact plan; do
not create a parallel approval stage or run a full benchmark suite for routine
edits.

## Post-change review (always for runtime code)

1. Inspect task-related committed, staged, unstaged and relevant untracked
   changes, not just the last edited file. Trace new/changed calls through real
   producers, consumers, observers, lifetime and platform boundaries.
2. For every changed runtime path identify its trigger (one-shot, per item,
   per event, per frame, periodic), maximum relevant size, multiplicative
   fan-out and owner. Compare old and new work: algorithmic passes, allocations
   and copied bytes, CPU/GPU operations, I/O, latency and retained resources.
   Include no-change, idle, cancellation and large-input cases when applicable.
3. Apply the checklist below and read matching sections of
   [review patterns](review-patterns.md) for concrete examples. A newly added
   avoidable heavy operation in a frequent path, unbounded queue/cache/work,
   or demonstrated regression is blocking; name the triggering workload and
   smallest correction. Do not label a cheap bounded operation a blocker merely
   because it has a theoretical alternative.
4. Fix blocking findings within the task, re-review the changed paths, and
   obtain relevant behavior/cost evidence using the existing gate. For ordinary
   low-cost paths a reasoned inspection is enough; for claimed speedups or
   consequential changed hot paths use a representative measurement or report
   precisely why it is unavailable. Never claim a measured improvement from
   code inspection, a green test suite or FPS alone.

Record the outcome in the design review: inspected paths/triggers, workload
and expected or measured cost change, blocking findings/fixes, remaining
evidence limitations, and verdict (pass / changes required). If a change has
no runtime effect, state that briefly and stop this review.

## Checklist

- **Algorithm and allocation:** avoid repeated full collection traversals,
  nested linear lookup, repeated normalization/serialization, large clones
  before filtering, unnecessary intermediate strings/Vec/JSON values, and
  allocating per item when existing borrowed slices, shared immutable data or
  bounded scratch storage suffice. Preserve order, Unicode semantics, payload
  bounds and checked mutations.
- **Rendering/GPU:** work proportional to the visible/changed region, not the
  full catalog or history; avoid rebuilding unchanged view identities, text
  shaping, image decode/upload, scene/buffer allocation or paint. Distinguish
  layout, paint, submissions, actual GPU work and presentation. Do not cap
  refresh or suppress valid frames to make a performance number look better.
- **Events and background work:** no unchanged-state notify, broad observer
  fan-out, duplicate polling/subscriptions or timer wakeups in idle, hidden
  or closed views. Scope updates to interested owners; coalesce only when
  observable order, final state, feedback and cancellation remain correct.
- **I/O and concurrency:** no blocking I/O or heavy parsing on foreground
  callbacks; avoid per-byte/row RPC, metadata query or process spawn. Batch
  where semantics permit; bound queue count and bytes, worker concurrency,
  retries, timeouts, and in-flight data. Do not trade responsiveness for
  starvation or weaken durable write/admission/security contracts.
- **Memory/lifetime:** assess cumulative requested bytes separately from
  retained memory and peak RSS/PSS; account for decoded pixels, GPU
  VRAM/GTT, shared buffers, retained callbacks, clones and per-window/session
  multiplication. Reclaim unused objects on close/cancel and handle late
  results; avoid speculative caching or unbounded reuse buffers.
- **Evidence:** compare representative work across small/large, unchanged/
  changed, warm/cold and loaded/idle conditions as appropriate. Verify exact
  output, UI behavior, and other observable contracts before accepting wins.

## Find the cost

1. Name the user action and the owner doing the work: typing, scrolling,
   streaming output, opening a panel, refresh or background synchronization.
2. Inspect the whole affected path, including consumers. Estimate frequency ×
   work per event, collection sizes and retained memory. Look for repeated
   scans/sorts/parsing, large clones, allocations, task spawning and fan-out.
3. For an optimization, capture a representative baseline using existing
   profiling, tracing, counters or a focused benchmark. Choose the metric that
   answers the issue: input/frame latency, calls/bytes, CPU or peak/retained memory.
   Record workload, build mode and environment; compare the same conditions.
   Use distributions or repeated samples for noisy timing, not one fast run.

Compare plausible solutions when the tradeoff matters. First remove avoidable
work or improve the algorithm/data access; then consider batching, incremental
updates or caching. Account for invalidation, memory and maintenance cost.
Do not introduce a cache/framework just because it might help later.

## Keep interaction responsive

- Render and input callbacks consume prepared state; perform I/O and expensive
  parsing/decoding in the appropriate adapter/service with bounded background
  work. Moving work to a task does not make it free: bound concurrency/queues,
  deduplicate equivalent requests and cancel obsolete work.
- Notify the affected owner only when its observable state changes. Coalesce
  bursts without losing the final update or delaying required feedback.
- Reuse stable view identities and unaffected render regions. For large lists,
  prefer existing virtualization and prepare only visible/needed data. Avoid
  rebuilding the entire collection for one row or reparsing text every frame.
- Check theme/font/scale changes, resizing, scrolling, focus, selection and
  content updates where affected. A reused frame must still respond correctly.
- Background watchers/pollers have a defined lifetime and cadence; share a
  source when existing ownership permits it. Stop unused work on close/disable,
  or explain why the underlying service must continue independently.

## Cache contract

Before adding or changing a cache, state:

| Concern | Required answer |
| --- | --- |
| Value | Which repeated expensive work is avoided; why reuse is likely |
| Owner | Who owns entries and releases them; reuse an existing cache if it fits |
| Key | All semantic inputs, revisions and relevant account/session/source identity |
| Freshness | Events/revisions that invalidate entries; TTL only where staleness is acceptable |
| Bounds | Entry/byte budget, eviction and in-flight request limit appropriate to the data |
| Delivery | Old results cannot overwrite newer state or cross an account/session boundary |
| Failure | Miss/error/cancellation behavior; retries and negative caching are bounded |

Keep authoritative state and access checks outside the cache. Release entries
when their scope ends; do not retain secrets or stale privileges for reuse.

## Verify the affected behavior and cost

Exercise cold/miss and warm/hit paths, changed inputs/invalidation, eviction and
late completion where applicable. Reuse public behavior tests and shared fakes.
Cost assertions may count externally requested work (for example network calls)
when reducing it is the requirement; avoid private-field and timing-flaky tests.

For render changes, use relevant GUI/render tests and inspect the actual affected
interaction when a GUI session is available. Check visual correctness as well as
work avoided, including idle and repeated updates. A compilation pass or a static
screenshot alone does not establish responsive interaction or correct invalidation.
Report measured before/after results and tradeoffs; operation counts establish
less work, not a measured latency improvement. If profiling or GUI execution is
unavailable, state exactly what remains unverified. Completion checks use `gate`.
