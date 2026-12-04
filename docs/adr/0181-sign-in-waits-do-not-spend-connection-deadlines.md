# 0181. Sign-in waits do not spend connection deadlines

Status: accepted

## Context

A chat's background connection or reconnect used a single absolute deadline:
60 seconds without a prompt, extended to 180 seconds once the user was asked to
sign in. Time spent entering a secret or unlocking the vault consumed that same
budget. The background session could be closed without completing the answer,
or before the transport had time to finish starting the shell after the answer.
Separately, an SSH server can close its unauthenticated transport while the
user is considering a question.

## Decision

- The chat's original connection-wait operation budgets a maximum of 60 seconds
  per stretch of machine connection work. While the terminal reports a pending
  user or vault question, the operation waits for human input. Leaving that
  state resets the machine deadline. Transport failure, detachment, session
  replacement, chat closure or Stop still terminate the original wait.
- The chat polls pending sign-in at 500 ms rather than the 150 ms connection
  cadence. A prompt not expressible through the chat's existing sign-in port is
  shown in the terminal tab, preserving its original receipt.
- If the SSH adapter observes that an unauthenticated link has closed when
  accepting a secret answer, or the send fails because it closed, it may
  establish that same route step once more. The new connection verifies its
  host key again and asks its own authentication questions. It never replays
  the old answer, including a keyboard-interactive code. Ordinary credential
  rejection is not a reason to restart a link. The original session source
  and cancellation continue to guard all work.

This amends the sign-in timeout consequence in [0011](0011-chat-configuration.md)
and the finite operation timing in [0044](0044-private-thread-coordination.md).
The per-hop route and trust semantics of [0060](0060-ssh-jump-host-routes.md)
are unchanged.

## Alternatives rejected

- Extending one absolute deadline still charges time spent with the user
  for the connection itself.
- Retrying the expired prompt against another SSH connection would replay
  an answer without authority for its new authentication question.
- Repeated automatic reconnections would mask real connection failures and
  increase work indefinitely.

## Consequences

A chat can remain waiting while its user enters a secret; there is no local
human-input countdown. Connection work remains bounded and the waiter retains
one original receipt and operation guard. MCP calls are limited by existing
bridge admission (one outstanding call per socket, four sockets per chat,
64 across the installation); cancellation continues checking original state.
A host that expires its sign-in grace period may require a fresh answer.
Ordinary connection attempts perform no additional handshake or caching.
