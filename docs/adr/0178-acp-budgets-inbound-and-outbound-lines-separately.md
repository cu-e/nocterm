# 0178. ACP budgets inbound and outbound lines separately

Status: accepted

## Context

Agent image admission allows a collection of 20 MiB of originals under
[ADR 0142](0142-live-transcript-and-image-admission.md). The same limit used to
bound both directions of the local ACP transport at 16 MiB of JSON per line.
Base64 expands a full selection to around 26.7 MiB before request framing. The
composer could therefore accept every original and lose the connection when
the transport rejected the prompt. Mapping each shared encoded image to an
owned SDK string also created an extra full copy before JSON serialization.

## Decision

The ACP adapter caps each inbound line at 16 MiB. Its outbound cap includes
that budget plus the maximum Base64 expansion of the domain's image collection
with room for separately padded blocks. Outbound lines still have a finite
length and exclude literal line breaks.

The adapter constructs the SDK prompt envelope around the neutral content
blocks. The blocks serialize in the existing content shape and retain the
shared image bytes through request preparation. The SDK owns the request
lifecycle and the adapter maps the typed response under
[ADR 0058](0058-neutral-agent-protocol-boundary.md).

## Alternatives

Using the same larger limit in both directions increases the cost of a line
from an external process. Lowering the raw attachment limit reduces the set of
originals users can send. Splitting one prompt across multiple requests changes
the user's turn and provider behavior. The directional budgets let the
existing prompt carry the admitted originals in order.

## Consequences

The transport can carry a full attachment collection alongside ordinary prompt
text and context. The larger outbound line can hold more application-owned
bytes during a send. Envelope equivalence and subprocess tests protect the
protocol shape. History and cloud transport have separate owners and limits.
