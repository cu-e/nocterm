# 0187. Empty workspaces can switch history without destructive consent

Status: accepted. Amends the confirmation rule in [0182](0182-workspace-chat-history.md).

## Context

An empty workspace has nothing to delete. The visible chat list may omit
offline accounts, older transcripts, pending writes or a draft in another window.

## Decision

The workspace editor asks the agent runtime to check the captured workspace
when switching off private history. An open document, reservation or retained
save requires confirmation. The local repository checks for transcript names
in the same held directories used by erasure, stopping at the first match.
Unreadable content counts as present. A failed check blocks the change.

If empty, the editor can change its draft quietly. Save checks again with new
claims blocked until publication completes. If a chat appeared, the editor
requests confirmation and leaves the preference unchanged. Changing the
default performs the same guarded publication for all inheriting workspaces.
A silent change never invokes erasure. Explicitly confirmed changes retain
the ordering and deletion rules of ADR 0182.

## Alternatives

Checking the visible list would omit records. Remembering an empty result
until Save would allow concurrent activity to invalidate the decision.

## Consequences

Opening the editor requires no history scan. An empty workspace may need two
background checks when edited and saved. Neither reads transcript bodies,
contacts a hub or removes files.
