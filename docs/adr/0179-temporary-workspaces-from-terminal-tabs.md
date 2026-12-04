# 0179. Terminal tabs can create session-only folder workspaces

Status: accepted

## Context

A connected ordinary terminal already holds the exact connection configuration and
observed working directory. The saved workspace wizard is unnecessary for a
temporary folder scope, and the focused terminal may differ from a tab whose
context menu the user opened.

## Decision

Extend [0067](0067-project-tabs-with-inner-surfaces.md): a folder workspace can
also be temporary for the lifetime of the application. Its checked definition,
claims, admission and surface identity are the same as a saved workspace.
CatalogState marks temporary IDs and excludes those definitions from every
durable catalog snapshot, including shutdown. Memory-only edits use the existing
checked publication owner and refuse an outstanding durable edit rather than
overtake it. Closing its outer tab closes its sessions but leaves the definition
available in the current process; it is not restored from disk.

A tab-context action names the exact original General Item. Projects checks
its connected parent receipt and observed absolute directory, and captures the
original session launch before opening the outer workspace. No current-tab or
different-host fallback is permitted. The workspace tab context opens the
existing definition editor. A same-host folder edit derives future terminal
launches with the new root from the original captured session, leaving existing
shells unchanged. A different host still invalidates the captured launch.

## Alternatives

A separate temporary tab implementation would duplicate context identity,
terminal placement, and lifetime rules. Saving and later deleting a definition
would leave temporary data on disk after a crash. Re-resolving a connection
after every directory edit could silently substitute different launch settings.

## Consequences

Temporary workspaces share all normal folder-workspace capabilities and limits,
including the bounded live catalog. Only persistent definitions are passed to
the repository. An unobserved directory must be reported rather than guessed.
