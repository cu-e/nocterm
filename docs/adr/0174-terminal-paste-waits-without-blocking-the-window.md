# 0174 — Terminal paste waits without blocking the window

Status: accepted. Extends the input contract in [0038](0038-private-terminal-state-owners.md).

## Context

A Wayland clipboard request asks another client to write into a pipe. That
client can take time to respond. The terminal used to read the pipe during the
paste action, so unrelated window input and drawing waited for the clipboard.
Moving the read out of the action creates a new ordering dependency between
the paste and later input to the same program.

## Decision

The Wayland adapter snapshots the selected offer when GPUI's asynchronous
clipboard API is called. It transfers pipe bytes and decodes them on the
background executor. Cached and locally owned contents are immediately
available. A late result may be used by its original caller, and only the
current offer can populate its cache. The adapter bounds concurrent reads,
bytes and waiting time. Dropping a read closes its pipe.

The terminal's input owner reserves the paste's place in the connection's
input order, capturing the negotiated paste modes from the action. It buffers
later user input while the read is pending, with a 64-entry and 4 MiB cap.
Completed reads and queued keys are admitted to the session in order, and
actual admission still precedes shell integration, live lease revocation and
viewport changes. An empty or failed read releases later input. Disconnect,
replacement, an authentication prompt and terminal disposal cancel the queue.

Program protocol replies can proceed during clipboard transfer. A new agent
command or directory change waits for a clear input order, using the existing
queue rejection contract while a clipboard read is pending.

## Alternatives

Moving a terminal action onto a worker without recording its position would
let typing overtake a paste. Keeping the order in the platform would couple
the platform clipboard to session and terminal mode state. Holding program
replies behind a paste could prevent the running program from making progress.

## Consequences

Other window actions can run while the Wayland source is preparing data.
Later input to the receiving terminal still depends on the paste's outcome.
Applications using synchronous clipboard reads keep their existing contract.
