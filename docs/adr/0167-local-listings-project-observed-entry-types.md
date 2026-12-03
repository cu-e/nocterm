# 0167. Local listings project the entry types each caller needs

Status: accepted

## Context

Explorer uses names, entry kinds and link flags for its rows. Path completion filters
the same enumeration to directories and links to directories. Both previously paid
to read complete metadata for every name. Actions such as opening or transferring a
file acquire and validate their own filesystem capabilities.

## Decision

Keep full metadata browsing and add a projected listing to the existing
`nocterm-session::local_fs::LocalFs` browsing boundary. Its purpose distinguishes
file rows from directory completion. Both preserve native names and ordering and
charge each observed leaf to the entry and display-name budgets. Adapters can
project their full listing by default. The same injected filesystem serves both
callers and keeps the typed errors and cancellation flag.

On Linux, `nocterm-localfs` reads type information from held-directory enumeration,
checks directory search access and uses descriptor-relative metadata for unknown
types. Directory completion probes link targets when needed. Enumeration supplies
an observation whose names or types can change before the next filesystem action.
This operation grants no strict or mutation capability.

## Consequences

The Explorer keeps only the projected fields. The shared directory reader can skip
full metadata, file rows and their sorting keys during completion. Other platforms
continue through the full-metadata implementation. Strict traversal, source
streaming and mutation retain the capability rules from [ADR 0017](0017-local-filesystem-capabilities.md).
The shared completion input and captured source still follow
[ADR 0072](0072-shared-directory-selection.md).
