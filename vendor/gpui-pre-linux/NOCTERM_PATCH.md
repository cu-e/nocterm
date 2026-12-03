# Nocterm GPUI Linux patch

This tree uses the published `gpui-pre-linux` 0.3.7 archive and its
Apache-2.0 license. The publisher records Zed revision
`1a28cff4b409169bac058bca40dfbfeb7621d19b`. The source receipt and
checksum are in [the patch manifest](../patches/sources.json).

The Wayland platform owns outgoing clipboard, primary selection and drag
transfers. Its event source retains the buffer and pipe until the data is sent,
the receiver disconnects or the event loop shuts down. It makes the descriptor
nonblocking and writes up to 64 KiB per readiness event so the window can process
input while the receiving application is idle. Each transfer of a single text
entry retains the immutable clipboard item and reads its existing string.
Concurrent readers can share those bytes, and a clipboard replacement leaves
an already-started transfer intact. Composite items follow the original text
projection.

Wayland ordinary clipboard reads requested through GPUI's asynchronous API
send a receive request for the current offer and await a nonblocking pipe.
A background task reads, decodes and prepares the cache copy. Canceling its
foreground owner closes the pipe, and a retired offer cannot publish into
the new offer's cache. The adapter allows four concurrent transfers, each
up to 16 MiB within four seconds. Cached and self-owned items still resolve
immediately. The desktop and Wayland protocol handlers live in modules by
responsibility.

X11 selection conversions wait on the dedicated connection's socket rather
than waking every millisecond. Clipboard reads through the asynchronous API
return self-owned content with its original metadata and receive external
content on a blocking I/O worker. At most four external reads can wait at once.
An external read allows up to 16 MiB and four seconds for selection conversion,
and dropping the foreground task interrupts the selection wait. External
results require the selection owner to match the captured X11 window before
conversion and at delivery. The synchronous and primary selection entry
points also use socket readiness.
