# 0.20.2 startup hotfix

The retail startup test of 0.20.1 reached UI layout parsing, then reported a main-thread stack overflow before renderer startup. Exact failing operation is unconfirmed. This patch reduces the risk from large Theora stack frames and increases the Windows main stack reservation. The decoder remains on one dedicated worker; no decoder context crosses threads. Requests and responses are bounded. Worker initialization and frame requests have timeouts, though a stuck worker cannot be forcibly stopped. Static fallback still applies when decoding returns an error.

Invalid decorative dashes inside original XML comments are removed from the in-memory parse input only. CDATA and processing instructions are preserved. Added three comment parsing tests. No original game resources or user-specific paths/logs are published.

XRAY_UI_STAGE identifies item icon lookup, mounted paths, font, cursor, map, video, DDS, audio and renderer entry. If startup still fails, use the last stage to narrow the investigation. Set XRAY_DISABLE_MENU_VIDEO=1 to bypass the decoder; XRAY_DISABLE_RETAIL_UI=1 bypasses the retail UI loader while preserving native UI and the world renderer. Unset the variables to restore standard behavior. These are diagnostic fallbacks, not complete retail fidelity.

Windows validation runs via the explicit build-request marker. CI success alone does not establish retail startup or FPS. Test with the same original installation and low quality, using a fresh preview save filename.
