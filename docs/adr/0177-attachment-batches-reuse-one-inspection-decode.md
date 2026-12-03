# 0177. Attachment batches reuse one inspection decode

Status: accepted

## Context

[ADR 0169](0169-single-image-previews-reuse-the-inspection-decode.md)
lets the first preview of a single attachment use the original's inspection
decode. A selection of several files validates every original and later decodes
each original again for its first preview. Admitting the originals before
scaling allows the composer to send them while previews are still loading.

## Decision

The Agent feature validates the files in their selected order under its existing
count and size limits. It asks for a transient preview source when inspecting the
last file. The whole selection must pass validation before the composer accepts it.
After acceptance, the existing handoff carries that source and the preparation's
physical work permit to the preview task. Earlier files and inspectors without a
transient source use lazy previews.

The cache continues to bind delivery to the original chat and request generation.
A stale or rejected handoff releases the source and its permit. The original
payloads retain their bytes and order.

## Alternatives

Scaling each preview during inspection delays acceptance of the originals.
Retaining several full-resolution decodes for one selection increases the memory
charge per admitted physical job.

## Consequences

Each selection can avoid one repeat decode while keeping at most one transient
inspection result under the preparation's permit. Each sibling preview acquires
its own permit. The existing per-image and shared preview budgets still apply.
