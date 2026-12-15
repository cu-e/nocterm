# 0186. The main tab bar opens sessions through its window’s connection source

Status: accepted

## Context

The empty part of a tab bar can belong to a connection pane, a folder workspace
or a local shell dock. A new session must open on the intended surface. Two
windows can also use different accounts with the same profile ID.

## Decision

The workspace owns the main bar gesture, the `[tabs]` preference and the
`LocalTerminalTarget::Main` destination. Both clicks must begin on free space
in the same header. The surface selects the clicked pane and the workspace
rechecks that selection before invoking the installed opener. The local dock
and nested workspaces retain their existing controls and destinations
([ADR 0067](0067-project-tabs-with-inner-surfaces.md)).

The app supplies one `nocterm_connections::TabBar` to the window and its lazy
settings page. It uses that window's retained connection store and the
application settings handle. The default opens a new session from the active
terminal's original specification, including its route. A local shell opens
in the main pane. Other choices use the latest foreground connection, a new
local shell or an explicit saved profile.

A saved choice contains a canonical profile ID and, for hub accounts, an opaque
partition key. The key distinguishes preferences. Only the current account
mirror can supply the profile and resolve its route. Unavailable choices use
the connection picker. Invalid jump routes retain the normal connection error.
All opens go through the window's session factory.

## Alternatives

Looking up the active tab by title or destination would conflate aliases,
profiles and routes. Persisting a copy of the session specification would
retain stale credentials and duplicate profile state. A single shared picker
would expose another window's profile list.

## Consequences

The double-click uses existing foreground history and normal authentication.
The app-wide saved choice needs reselection in another account. The profile
list lives with its settings control and follows committed profile changes.
