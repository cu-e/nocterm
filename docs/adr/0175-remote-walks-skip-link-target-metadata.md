# 0175. Remote walks skip link target metadata

Status: accepted

## Context

The Explorer uses directory rows for browsing and for recursive statistics.
Download and relay discovery also traverse remote directories. Browsing needs
the target kind of a symbolic link to offer directory navigation. Walks skip
symbolic links, so resolving every link in those listings adds network work
whose result the walk discards.

## Decision

The session contract provides `RemoteFs::read_dir_for_walk` for recursive
consumers. It preserves the entries and link flags. Link target kinds and sizes
can be unresolved. An implementation can delegate to the existing browse
listing. The SFTP adapter shares the directory open, page, validation and
close path with browsing and omits the target lookups for the walk projection.

Explorer counts its accepted root listing in server order and uses the walk
projection for descendants. Download and relay discovery use the walk
projection for their directory listings. Each consumer still decides whether
it can enter an entry. Activity remains tied to the original session
capability and the existing request cancellation rules.

## Alternatives

Resolving links in both projections keeps one response policy but makes a
walker wait for targets it will skip. Adding a separate traversal port would
duplicate session capability wiring for the same read authority.

## Consequences

Browsing still resolves links for navigation. Recursive listing work is bounded
by directory pages and the existing validation limits, without another
request per link. The adapter closes each directory handle after completion,
failure or cancellation.
