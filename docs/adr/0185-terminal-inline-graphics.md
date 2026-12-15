# 0185 — Terminal graphics follow grid cells

Status: accepted. Extends [0042](0042-terminal-installed-dependencies.md).

## Context

Plots and images arrive as arbitrary fragments of untrusted terminal output.
The renderer may be hidden or showing history by the time decoding finishes.
Counting newlines separately from the emulator would lose track of scroll
regions, alternate screens, erasure and reflow.

## Decision

With a decoder installed, VT frames direct Kitty transfers, inline iTerm2 files
and SIXEL alongside its bounded OSC guard. A small header probe determines the
initial cell rectangle. Only encoded data and numeric identifiers are retained.
File, temporary file and shared memory transports are unavailable, including for
local terminals. No control can ask the decoder to open a path.

A marker on the first cell of each occupied row contains a placement generation
and row offset. These markers live in the emulation library's optional cell
metadata and follow normal grid operations. A snapshot projects only surviving
visible spans. A reclaimed slot rejects stale markers without walking history.
Text, search and selection have no encoded payload or replacement characters.

The app supplies the native image codec through the VT decoder port at terminal
installation. A visible grid requests one pending decode at a time and shares
two physical workers across that installation. The grid retains decoded frames
by source allocation identity, drops off-screen images from the atlas and
schedules only its nearest active animation deadline. Completion cannot paint a
different allocation, even after a reset.

## Consequences

The emulator bounds source and placement counts, including named off-screen
images. Eviction can remove a graphic from older scrollback. A damaged or
unsupported image can leave its reserved cells blank. Geometry stays fixed on
decode completion. Only row anchors survive edits, so a partial horizontal
erase away from the anchor does not cut holes in a raster. The user-facing
formats and limits are in [terminal graphics](../TERMINAL_GRAPHICS.md).
