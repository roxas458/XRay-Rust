# X-Ray DB research (0.2.0)

The public documentation for X-Ray describes a virtual filesystem, aliases from fsgame.ltx, DB/XDB archives and chunked streams with a high-bit compression flag.

References:
- https://deepwiki.com/ixray-team/ixray-1.6-stcop/2.7-virtual-file-system-and-resource-loading
- https://xray-forge.github.io/xrf-book/tools/cli/archive.html

The independent experimental inspector assumes consecutive little-endian u32 tag and u32 payload-size fields, followed by that many bytes. It masks the tag's high bit and reports it as a compression marker. Synthetic tests validate bounds and seeking, not retail compatibility. Valid-looking envelopes alone do not prove an input is a DB archive.

Remaining: verify header layout, directory records, mount aliases, compression and regional variants against legitimately supplied retail fixtures; validate file offsets, sizes, CRCs and precedence; then mount supported archives read-only. No extraction, decompression or archive entry indexing is implemented. No third-party code or game assets are bundled.
