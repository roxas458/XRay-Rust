# 0.19.0 — Original CoP Menu, HUD & Interface Fidelity

## Implemented source changes
- Inventory uses variable-size icon cells from the original item atlas, click selection, equipment slots and native drop/equip operations. PDA lists actual recorded task states. Save/load screens show the existing validated single .xrsave slot and confirmation.
- Original menu XML sound tags menu_music and whell_click resolve local OGG assets. Menu music stops on gameplay and repeats when finished; menu state changes and actions trigger the click. Existing audio cache and 32 MiB separate menu budget apply. Split stereo pairs and very long music may remain unsupported.
- Original bitmap font coordinates from symbol_coords / mb_symbol_coords INI and matching DDS for the authored font. Cyrillic legacy mapping is Windows-1251; missing glyphs fall back to egui text. Not all original font types or language-specific aliases are supported.
- Original cursor first 40x40 texture region when present; static cursor, not original animated cursor controller.
- Authored level map from game_maps_single.ltx bound_rect and texture, player position mapped into it. HUD/PDA map preview is whole-level, not a cropped rotating original radar; no original quest markers or NPC radar.
- Original menu OGM references are matched against mounted paths. Recognised Theora/OGM header. Optional local FFmpeg executable via XRAY_FFMPEG (absolute path). Bounded 64-frame 384x216 8-fps loop, not full original video playback, no audio track. No decoder shipped or auto-installed; static fallback by default. Decoder runs synchronously at startup; no subprocess timeout yet, use only a trusted local executable and original installed resources.
- Native controls and original decorative art for dialogue/settings/PDA. Unsupported retail XML widgets, original Lua controllers, full radar, status effects, full PDA tabs, drag-and-drop, multi-slot saves, menu difficulty/campaign startup and exact visual fidelity remain outstanding.
- New tests cover font coordinates, map bounds, sound tags, OGM header and frame selection in addition to the grid tests. Tests written but not executed. No automatic builds, no compilation or visual validation. Original art, audio, video, and fonts are read locally only.

Optional local video test after a successful manual build, if FFmpeg is already installed:

    $env:XRAY_FFMPEG = 'C:\Tools\ffmpeg\bin\ffmpeg.exe'

Use the actual local executable path. Then run the standard play-session command. XRAY_MENU_MEDIA, XRAY_MENU_OGM and XRAY_MENU_VIDEO diagnostics indicate which resources resolved. Without this setting the decoder is not launched. No claim of exact retail menu reconstruction until tested.
