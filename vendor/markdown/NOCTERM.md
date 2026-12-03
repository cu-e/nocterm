# Nocterm changes to markdown-rs

The base is the published markdown 1.0.0 crate from wooorm/markdown-rs,
revision `1506572f9b406431402928f3a8b3df0b4ae2d8f5` (MIT). The archive
and the patch that reconstructs this directory are pinned in
[the vendor manifest](../patches/sources.json).

Nocterm batches tokenizer edits by source offset. It keeps their order at each
offset, updates event links using the existing position adjustment, and
reuses the event buffer when existing capacity is sufficient. The fork uses
the published parser API and dependency set.
