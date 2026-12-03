# 0176. Agent previews use bounded pixels

Status: accepted

## Context

The native adapter scales pixels, then PNG-encodes them for the display workflow
introduced by [0035](0035-injected-image-codecs.md). Agent copies and decodes that
PNG to display the preview. [0169](0169-single-image-previews-reuse-the-inspection-decode.md)
already allows the first preview to share the source decode with inspection.

## Decision

The existing thumbnailer and single-use decoded source expose a display projection.
Its pure result carries either a checked PNG or tightly packed owned RGBA8 pixels.
The domain checks nonzero dimensions, request bounds, exact byte length and bounded
buffer capacity. Implementations of the encoded operation can use the default
projection. The native adapter moves the resized pixels directly when serving it.

Agent converts RGBA8 to BGRA in place and moves the allocation into its GPUI frame.
The existing preview cache compares frame dimensions and exact BGRA bytes before
sharing a ready image. It charges the allocation and its atlas estimate. Its existing
generation, working reservation, cancellation and last-reference eviction rules apply.
Prompt and transcript payloads retain the original encoded source.

## Alternatives

Transporting PNG for display preserves a single result shape and spends CPU and
allocations on compression and decompression. Passing a GPUI frame across the
port would couple the native adapter and AI domain to the renderer. A separate
port would duplicate capability wiring for the same bounded decode.

## Consequences

The native display path avoids a PNG round trip. Other implementations can keep
returning a checked PNG. Image cache identity follows actual presentation bytes.
