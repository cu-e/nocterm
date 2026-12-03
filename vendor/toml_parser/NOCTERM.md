# Nocterm TOML parser changes

This fork starts from the published `toml_parser` `1.1.3+spec-1.1.0`
crate at upstream revision `4ec099fed591a172f82007cb2f9d605985bbecee`.
The archive checksum and replay instructions are in
[`vendor/patches`](../patches/README.md). The source retains its upstream MIT
or Apache-2.0 license.

The TOML lexer uses winnow's existing SIMD search feature. The basic and
multiline basic string decoders scan runs of allowed bytes in 32-byte blocks,
then apply the existing scalar predicate starting at the first block with a
rejected byte. The same byte predicates determine whether decoding stops at
escapes, delimiters or control characters. Non-ASCII bytes remain allowed, so
the resulting offsets stay on UTF-8 boundaries. The decoder keeps the existing
escape handling, error spans and output allocation.

The token vector reserves at most 16,384 slots up front. It grows as needed
for documents with more tokens. This bounds the initial reservation for files
dominated by long strings or comments.
