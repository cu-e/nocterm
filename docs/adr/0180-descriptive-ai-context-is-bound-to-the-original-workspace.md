# 0180. Descriptive AI context is bound to the original workspace

Status: accepted

## Context

A saved connection's existing description reaches attached agents through the
connection directory. Users also need notes for themselves, and descriptive
context for a workspace rather than an individual connection. Chats retain their
original live surface independently of window selection.

## Decision

A profile retains the existing serialized `description` as AI-shared text; the
editor names that purpose explicitly. Human-only `notes` is a separate optional
persisted value and is absent from the connection directory's projections.
A workspace definition has an optional `ai_description`. Both new draft values
default to empty in existing documents and are bounded by byte length when edited.
Neither description grants execution or credential authority.

The project feature projects its current name and AI description to the original
inner surface, alongside its other inert metadata. The chat seat reads that
projection through the exact live surface receipt when producing agent context.
A hidden live surface remains readable; a closed or replaced surface does not
redirect to another workspace. General has no workspace descriptor.

The neutral AI context codec redacts this user text and escapes delimiter
characters just as it does connection descriptions. When present, workspace
metadata is included even with no attached terminals; the format for General
without workspace metadata does not change.

## Alternatives

Reusing a single connection text field for both notes and AI context would either
expose human notes to agents or remove existing agent context during migration.
Reading the selected workspace would misdescribe chats working in hidden
surfaces. Storing a copy inside chat history would create another stale authority.

## Consequences

Description and notes stay with their respective saved definitions; only explicitly
AI-facing text enters context. A bounded inert surface projection updates with the
definition and avoids per-render formatting or new I/O. Edits do not change project
identity, session authority or chat history ownership.
