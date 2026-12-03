# 0169. Single image previews reuse the inspection decode

Status: accepted

## Context

[ADR 0035](0035-injected-image-codecs.md) assigns physical inspection and thumbnail
encoding to the native image adapter. [ADR 0142](0142-live-transcript-and-image-admission.md)
bounds physical work across windows and shares preview identity across the composer and
transcript. Pasting or selecting a single image still decodes it during inspection and
again for its first preview.

## Decision

The existing inspector can return a single-use decoded preview source with the inspected
original. Only in-flight work holds that source. The composer admits the original as soon
as inspection and prompt encoding finish. It hands the source and the same physical work
permit to the existing preview request after the original chat and composer accept the
attachment. The preview cache admits and delivers its result using the existing source key,
byte budget and request generation.

A stale attachment, rejected cache request or cancelled task releases the source and
permit. Inspectors with no decoded source and multi-image selections use the existing
lazy preview path. The prompt and history retain the same original encoded data.

## Alternatives

Keeping the full decoded buffer with the prompt would extend its lifetime through the
composer and transcript. Building the thumbnail before admitting the original would
hold Send until resize and PNG encoding completed.

## Consequences

Single-image previews can reuse their inspected pixels without another physical decode.
The preparation and preview tasks share one existing slot during the handoff. The
decoder, attachment and preview limits continue to apply independently.
