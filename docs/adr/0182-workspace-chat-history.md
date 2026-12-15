# 0182. Workspace history can follow General without redirecting terminals

Status: accepted. Amends [0067](0067-project-tabs-with-inner-surfaces.md) and
[0069](0069-workspace-chat-launch-boundary.md).

## Context

Some users want to keep a single local chat list when entering a workspace.
Selecting that list must preserve the workspace in which a chat obtained its tools.
The visible list can omit old records, hidden chats and pending writes.

## Decision

The Workspaces settings section supplies a private-history default, initially
enabled. A checked workspace definition can override it, including in the
session-only catalog. General and each private workspace remain independent
collections within the captured local environment. A workspace using shared
history selects General. A new chat binds the exact surface that created it
and validates the chosen document scope separately. Already open chats keep
their seats. The existing move and restore rules still apply.

Disabling private history in the editor requires a destructive confirmation and
takes effect on Save. Changing the default off requires confirmation of the
inheriting set. The runtime admits one change at a time, withdraws document
claims, discards affected catalog generations and directs panels to release
their retained chats. It blocks new claims in the affected contexts until
completion. The keyed writer supersedes pending saves and serializes the
erasure after any running write, including during shutdown. Only after a
successful erase does the checked preference publication start.

The erase port targets workspace IDs on this device across local history
partitions. It cannot remove General or call a remote chat service. The
adapter checks held descendants and transcript headers without loading bodies.
Hub chats are owned by the account and remain on the hub.

## Alternatives and consequences

Copying private documents into General would disclose conversations the user
asked to delete. Iterating visible rows could miss older or hidden chats.
Deletion across files is irreversible and can partially succeed. A storage
failure leaves the previous preference in place and the user may retry.
Closing a settings view after committing a change does not cancel the writer.
