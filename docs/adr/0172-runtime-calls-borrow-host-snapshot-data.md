# 0172. Runtime calls can borrow the host's snapshot data

Status: accepted

## Context

The plugin host assembles observations, settings, storage and previous effect outcomes for each
call. Copying the entire stored map before the adapter serializes it allocates strings and map
nodes for every invocation, including renders that yield the same view. The installed data already
lives through the synchronous call.

## Decision

The runtime port accepts a call-scoped `SnapshotRef` for rendering and events. The plugin host
keeps the installed data in its registry and lends storage from the same entry that supplies the
runtime instance. Observations and outcomes are still prepared for each call. The guest-visible
settings are resolved from stored fields using the shared schema validator. The projection skips
secret fields before reading their stored values.

The declarative runtime reads the borrowed input and the WASM adapter encodes it in the existing
ABI v1 order. Rust runtimes that use the owned snapshot methods can rely on the port defaults to
materialize the scoped input. The guest SDK continues to read its decoded input from WASM memory.

The grant, observation cadence, request admission, execution budget and effect settlement follow
[ADR 0090](0090-user-plugin-host-and-passive-providers.md) and
[ADR 0091](0091-user-plugin-code-runs-in-process-on-wasmi.md).
[ADR 0170](0170-code-plugins-can-borrow-storage-for-keyed-reads.md) governs borrowing on the guest
side.

## Alternatives

A shared pointer to a stored map would let a runtime retain it beyond the call and would change the
shape of a snapshot for existing consumers. A per-package cache of encoded bytes would need keys and
invalidation for changing storage, observations, settings, outcomes and terminal context. A scoped
borrow uses the existing owner and requires no invalidation.

## Consequences

Built-in runtimes can use the same data through the end of each synchronous call. The host performs
setting validation against the current stored values on every call, including after a package or
data change. Tests can compare the exact serialized bytes for both runtime entry points and keep
the owned guest API and version unchanged.
