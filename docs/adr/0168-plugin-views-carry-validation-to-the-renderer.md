# 0168. Plugin views carry validation to the renderer

Status: accepted

## Context

The plugin host accepts a serializable view from a guest. Its nodes and refresh request are
public data. The host sanitizes strings and validates the complete arena before accepting the
reply. Previously the application kept an additional copy of the view for equality checks and
the renderer repeated validation on each changed reply.

## Decision

`nocterm-plugin-api` issues an opaque `ValidatedView` after sanitizing and validating a raw view.
It exposes read-only data and can be consumed back into an editable view, which must be checked
to regain the validated type. The guest protocol still uses the raw view. Guest validation
failures continue through the host's existing refused-reply policy, and callers that supply raw
views directly to the renderer still go through the same validation.

## Consequences

The renderer owns the displayed nodes and compares subsequent accepted replies to them. A changed
reply transfers its nodes into the renderer. Equal nodes keep the existing layout and fold state.
The shell reads the requested refresh independently of that comparison. Following a fault, the
next successful reply replaces the fault display even if it contains the earlier nodes.
