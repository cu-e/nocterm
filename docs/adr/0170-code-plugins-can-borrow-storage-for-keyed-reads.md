# 0170. Code plugins can borrow storage for keyed reads

Status: accepted

## Context

[ADR 0091](0091-user-plugin-code-runs-in-process-on-wasmi.md) sets the ABI and the execution
budget. [ADR 0092](0092-plugin-sdk-and-developer-sessions.md) puts guest decoding in the SDK.
A guest with hundreds of stored entries can spend most of its budget constructing the
owned storage map before it reads any key. The additional first-call translation can
then use up the remaining fuel.

## Decision

The ABI decoder can keep storage strings borrowed from the input for one call. It still
checks the original byte limit, wire encoding and string validity. Lookup preserves the
last value for a repeated key. The SDK exposes this path through `TypedPlugin`,
`TypedCx` and the `typed` form of `export!`. The test host can run either dispatch.

The typed context serves individual keys and the existing typed observation and setting
reads. The ordinary `Plugin` and `Cx` keep the owned snapshot for guests that need to
enumerate it or use fields outside the typed reads. The Focus Timer uses the typed path.
The encoded calls, exports, permissions and Wasmi budgets are shared by both paths.

## Alternatives

Materializing the whole map on the first call to `snapshot()` added enough fuel to make
a previously successful warm call fail near the storage limit. Raising the call budget
would apply the extra fuel to every guest. Eager translation made large modules with
unused code more expensive to load.

## Consequences

A plugin that reads a few stored keys can avoid constructing a map on each call.
Each lookup scans the bounded list of stored keys, which suits a small number of reads.
A guest needs to be rebuilt to adopt the typed SDK path.
