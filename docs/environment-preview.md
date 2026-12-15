# Environmental preview 0.7.0

- Level-scoped texture lookup uses XRF's original material resolver and checks level-local resources before shared textures. Resolves the shader library and scripted descriptions; does not execute original shaders.
- Terrain preview composes up to four diffuse layers using RGBA mask channels, with approximate tiling and base mixing. Terrain-prefixed names also receive the terrain fallback if the shader declaration cannot be resolved. If no original terrain inputs resolve, logs a neutral placeholder; this is not a successful asset resolution.
- Reads the third shader texture when named lmap and samples its alpha as approximate hemisphere occlusion at stored lightmap UVs. No full retail lightmap equation or separate sun pass.
- Cutout and alpha blend pipelines use authored reference where available. Blended batches sort by approximate center; additive and multiplicative modes are approximated as ordinary alpha blend. Invisible draw modes are skipped. Water uses tint/alpha only; no reflection or refraction.
- A simple sky-colored background and distance fog provide atmospheric preview, not original sky textures, weather, sun or clouds. Reads level.details library/planting counts only; grass geometry, collision placement and wind are future work.
- Texture presets low/medium/high: 256/512/1024 px and 96/128/160 MiB approximate base texture budgets; 32 MiB CPU lightmap cache. Scene validation still caps aggregate resident mesh and texture bytes. Texture composition and parsing can transiently allocate more.
- Four new CPU tests for mask blending, missing layers, lightmap sampling and quality parsing. No 0.7.0 compile/test/GPU validation performed. Run the existing manual Windows workflow when requested. No automatic builds.

Retail checks: check-world and view-world for zaton (default low); compare missing/fallback/terrain_baked/terrain_fallback and lightmap diagnostics. Inspect terrain, vegetation, water and transparency visually before claiming a fix.
