# Images and plots in a terminal

In a local or SSH session, send a raster using a terminal graphics protocol.
For a quick test in a POSIX shell, run this inside Nocterm with a PNG, JPEG,
GIF or WebP file. Change the filename to point to a file on the session host.

```sh
show_image() {
    printf '\033]1337;File=inline=1;width=60%%:'
    base64 < "$1" | tr -d '\r\n'
    printf '\007\r\n'
}
show_image plot.png
show_image animation.gif
```

For a plot, save it as a PNG and use the same function or select the plotting
tool’s SIXEL output. This small standalone SIXEL example draws three bars.

```sh
printf '\033P0;1q"1;1;96;18#1;2;28;76;95!24~-!64~-!96~\033\\\r\n'
```

## Automatic detection

New local terminals set `TERM_PROGRAM=nocterm-kitty-graphics` so clients such
as [Codex CLI 0.177.3](https://github.com/openai/codex/blob/rust-v0.177.3/codex-rs/tui/src/terminal_capabilities/images.rs#L184-L200)
can select direct Kitty transfers. The configured `TERM` stays unchanged.
Nocterm sets `COLORTERM=truecolor`. When a headless launcher uses `TERM=dumb`,
its `NO_COLOR` flag is cleared for the new PTY. Explicit session environment
settings take precedence.

Open a new terminal after updating. For an existing POSIX shell or an SSH
session where the program name is unavailable, try `TERM_PROGRAM=nocterm-kitty-graphics codex`.
Use a direct terminal session for this check, as multiplexers can change
the graphics protocol.

## Supported output

- [iTerm2 inline files](https://iterm2.com/documentation-images.html) including
  multipart transfers. Width and height accept cells, pixels, percentages and
  automatic sizing. GIFs play with their original repeat count and a minimum
  frame interval of 20 ms. WebP shows the first frame.
- [Kitty graphics](https://sw.kovidgoyal.net/kitty/graphics-protocol/) direct
  data transfers, with chunking, zlib, raw RGB/RGBA or encoded images.
  Supports transmitting and placing by image ID, deleting by ID or clearing all.
  Send an animated GIF as an inline file. Kitty animation commands, virtual
  placements, shared memory and path-based transports are outside this subset.
- SIXEL with square pixels, RGB/HLS palettes, repeats and transparency.

A multiplexer or an intermediate terminal may filter graphics sequences.
Output remains subject to ordinary terminal recording settings. Image data is
excluded from search and copied text.

## Limits

One transfer can contain up to 24 MiB including base64 expansion. Each raster
fits within 4096 pixels per side and 4,194,304 pixels total. Each animation has
at most 256 frames and 32 MiB of composed pixels. Reduce the image dimensions
or frame count if the reserved area stays empty.

Each terminal retains up to 64 sources within 32 MiB and 128 placements.
Older images can expire from scrollback. A visible grid keeps up to 64 MiB
of decoded pixels. Inactive windows and reduced motion show a still frame.
