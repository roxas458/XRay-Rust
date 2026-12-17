# 0.50.0 — Native Call of Pripyat Main Menu & Retail UI Reconstruction

Planned next milestone, not implemented in 0.49.0. Shift focus from rendering experiments to original game presentation and interactive UI.

1. Audit existing xray-ui retail parser, retail_gui, panels, video, src/retail_ui.rs and GPU UI integration before editing; compare original OpenXRay menu/UI architecture and XRF resource resolution.
2. Load user-owned Call of Pripyat 1.6.02 XML, DDS texture atlases, fonts, localization and available audio/video from installed game files. Do not redistribute proprietary assets.
3. Reconstruct menu composition, scaling, background, hover/pressed states, animation, keyboard/mouse navigation and focus.
4. Connect New Game/difficulty, Load, Save, Options, Credits and Exit to actual implemented runtime capabilities; disabled/unimplemented functions explicitly identified.
5. Audit HUD, inventory, PDA, dialogue, trade, map, pause menu and settings. Stage full interface restoration over subsequent milestones if needed.
6. Add tests for XML parsing, missing assets, localization, 4:3 and widescreen coordinates, input and menu transitions. Manual Windows build and original-game screenshot comparison required before claiming parity.
