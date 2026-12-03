# 0166. Settings pages can own a bounded scroll viewport

Status: accepted

## Context

Settings normally scrolls each page as a document. Keymap renders a long table
of editable bindings, and constructing all matching rows on every input event
can delay the next keystroke. A virtual list needs a definite viewport height.

## Decision

A complete native page factory can request a viewport through
`SettingsPageSpec::with_viewport`. Settings supplies the remaining height after
its navigation and diagnostics. The requested page owns its scroll position and
focusable controls. Ordinary pages continue to use the host's per-page scroll
handle for document scrolling and anchors.

Keymap keeps its search and column headings above the virtualized rows. It owns
the prepared row projection and invalidates it on keymap revision or query
changes. Rebinding, persistence, save errors and page lifetime still use the
supplied installation and lifecycle in [ADR 0051](0051-retained-keymap-installation.md).

## Alternatives

Putting a fixed-height list inside the host scroll would add a second scrolling
region and leave unused space on larger windows. Reimplementing the host scroll
in each page would duplicate focus, diagnostics and anchor handling across
ordinary settings forms.

## Consequences

The host can drive either layout through the existing SettingsPageSpec.
Pages requesting a viewport are responsible for keeping their contents
reachable at the height supplied by the host.
