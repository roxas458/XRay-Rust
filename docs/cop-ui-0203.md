# 0.20.3 — Original CoP UI Resource Resolution & Menu Restoration

The 0.20.2 retail test displayed the first menu frame and decoded the bird video; original static textures, font, music and cursor did not resolve. This revision addresses loader limitations without shipping retail assets.

- Both original texture description forms: file_name children and file name attributes. Texture IDs map to authored rectangles. Additional descriptor filename patterns, authoring suffix normalization, case-insensitive mounted-path lookup and existing VFS DDS resolver. Unique leaf fallback is restricted to UI/font directories; ambiguous resources are not guessed.
- Inventory atlas prefers mounted ui_icon_equipment.dds, then ui_item_icons.dds. Menu assets prioritized within the existing 64 MiB image budget. Individual resource resolution and mounted DDS counts are logged. If the required archives are not mounted, resolution alone cannot recover their contents.
- Font names can resolve through original system/fonts LTX texture aliases. Legacy coordinate, fixed-cell and proportional-cell INI formats. Fallback font remains if the selected atlas/glyphs are unavailable.
- Authored buttons_region, menu height, centered captions and single-player pause page. Complete original UI hierarchy, animation controller and pixel-perfect rendering remain unimplemented.
- Up to four distinct authored OGM references, each with a separate native worker and texture; aggregate compressed input 32 MiB. Bird/water clips may play concurrently when both references resolve. Existing decode worker limits and static fallback retained; scheduling is synchronous per UI update and not yet benchmarked. One optional buffered FFmpeg fallback only.
- Menu sound declarations searched in menu-related XML, original stereo OGG preferred, split _l/_r tracks combined only when rates and lengths agree. Existing OGG duration/cache limits still apply. No music synthesized and no unrelated sound substituted.
- Original cursor still requires the mounted atlas and compatible animation metadata; HUD/inventory artwork depends on resolved original texture IDs. No full exact retail layout claimed.
- Six new source tests for atlas formats, suffixes, path resolution, menu region and legacy font cells. No tests or builds executed. Manual workflow_dispatch only; no automatic push trigger. Original resources remain local.
