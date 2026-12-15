# 0184. Images keep their place among the words of a prompt

Status: accepted

## Context

A person can refer to an image on either side of a sentence. The native
editor already supports atomic tokens. The local queue and the hub both
store a text field separately from the ordered attachments. ACP and the
live transcript already represent a message as an ordered list of blocks.

## Decision

The desktop composer inserts a native token at the caret for each admitted
original. The token's text is U+FFFC, the Unicode object replacement character.
Its identity belongs to one editable document. The chat continues to own the
live originals in token order. Native undo can restore recently removed images
from a bounded list held for the life of that input document.

The AI domain pairs each marker with the next picture only when their counts
agree and at least one picture is present. Older prompts and mismatched input
keep their text followed by the attachments. Files other than pictures stay
outside this sequence. The service uses the same expanded blocks for the
transcript and the agent request. The ACP adapter already sends those blocks
in order ([0178](0178-acp-budgets-inbound-and-outbound-lines-separately.md)).

The hub adapter encodes the same markers into ordinary message text, in
the order of uploaded PNG, JPEG, GIF and WebP pictures. On history replay
and incoming turns, a missing or unverified original leaves a named picture
reference at its position. The reference cannot be opened as a local file.
The hub wire fields and local history versions remain unchanged.

## Alternatives

Placing thumbnails above the input loses the intended position. Splitting
the message into several requests changes turn boundaries and ordering.
A separate list of byte offsets needs a new format and every editor operation
would have to translate those offsets.

## Consequences

The [image admission limits](0142-live-transcript-and-image-admission.md)
also bound undo storage independently of active originals. The preview
cache still owns bounded display pixels ([0176](0176-agent-previews-use-bounded-pixels.md)).
A hub restore fetches newest pictures first, within one prompt budget and
two seconds in total. Incoming turns use a 750 ms budget for optional
pictures and share an image allowance while events wait for consumption.
Local history retains the existing replacement text for oversized sent originals.
Older clients may display the object character without positioning its image.
