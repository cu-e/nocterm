# 0183. New chats inherit explicit composer choices for their agent

Status: accepted

## Context

An agent can offer model-specific controls, switches, an approval policy and a
separate mode picker. Remembering only the model and effort silently reset the
rest when a new chat opened.

## Decision

This supersedes the restriction on new-chat defaults in
[0010](0010-session-lifecycle.md). The per-chat ownership in
[0011](0011-chat-configuration.md) still applies.

An explicit selection updates the chat and its agent's defaults in `agents.toml`.
Separate modes have their own key space alongside ordinary option IDs. A hub
agent uses its existing identity derived from the hub and agent. Server flags
represent attachments and remain local to the chat.

Only a newly created chat takes the defaults. Restored chats and forks keep
their own settings. The existing session reconciliation checks each selection
against the current menu and rechecks dependent options after each reply.
Provider reports can update the chat and cached menus. They cannot change
the user's defaults.

## Alternatives

Copying all reported values would carry server access into a new conversation
and let an old chat silently change the approval policy for future ones.
Using a synthetic option ID for modes could collide with a provider's option.

## Consequences

An explicitly chosen permissive mode carries over to new chats with that agent.
When the provider withdraws a choice, its own value stands. Old preference
files still load and have no separate mode choice.
