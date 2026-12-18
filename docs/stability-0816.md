# 0.81.6 — Inventory, HUD & Interface

## Runtime changes

- Gameplay HUD and inventory use a distinct, text-first egui layout independent of proprietary UI art. The HUD shows actual session health, stamina, radiation, carried mass, assigned quick-slot counts, time, nearby holder markers and active task directions. Correct the radar's vertical transform to match the camera's negative-Z zero-yaw convention. Distant active objectives are indicated at the radar edge. This radar is schematic and does not render a terrain map.
- Inventory shows carried items and nearby partner inventories, search by localized name or section, 12-row pages, equipment slots, item details, and a visible drag label. Drop into a compatible equipment slot, reorder carried items, exchange with containers and stage trade with an online merchant. Use buttons remain available. Release is resolved once against visible targets; focus loss, partner change and leaving the inventory cancel pending gestures.
- Trade requires an explicit confirmation of the quoted price. The runtime rechecks price, ownership, proximity, balances and capacity before committing. A partner switch rebuilds its prices and contents. Drop remains limited to instances with allocated world visuals. Search spans the ownership list, with up to 2048 matching rows materialized per side (refine search when the cap is reached).
- Optional virtual item parameters are read from resolved configuration data for both placed and generated supply items. Unsupported stats are omitted. Only supported immediate health, stamina and radiation effects are applied; other effects and full combat/condition simulation are out of scope. An item without an applicable state change remains in the bag.
- Consumption retains an immutable instance identity with a consumed owner, clears equipment, decreases carried mass and produces the existing inventory-removed story event. The renderer commits the inventory, story and vitals together. Consumed items cannot be picked up, equipped, exchanged or consumed twice. Lua object record reports consumed ownership explicitly.
- F1–F4 consume a supported assigned item directly; for other assigned items they open the inventory with the selected item. Existing assignments are session-local. The I/P shortcuts no longer close a screen while egui needs keyboard input.
- The existing native save includes an optional, bounded radiation value (defaults to zero for older saves). Used items remain represented by their original IDs. New snapshots with consumed instances require 0.81.6 or later. No environmental radiation source is implemented here; radiation is an actual stored condition value that can be changed through the game API and supported virtual effects.

## Verification

Nine new Rust test functions cover optional configuration fields, invalid profiles, use-once ownership and effects, rejected use, save/restore of consumed instances, direction-bound trade quotes, radar rim projection, cardinal directions and legacy radiation defaults. Existing tests for capacity, exchange, story records and saves should also be run.

No native build, Rust tests, workflow dispatch or real GPU session was initiated. The source-only check covered camera-relative radar orientation and bounded effect arithmetic. Static patch and save/ownership call-site review cannot establish compilation or runtime behavior.

Manual validation for 0.82.0:

1. Verify HUD at typical desktop resolutions, rotate without moving, check cardinal labels, nearby holder markers and active task rim directions.
2. Open and search the bag; test typing I/P, drag/reorder, equipment replacement, unequip, unsupported drops, focus loss and leaving with a pending drag.
3. Use a supported item when conditions are below maximum; verify one instance is consumed, weight and quick-slot count change, and no effect at full condition leaves the item intact. Verify quick use and failed actions.
4. Save, load, compare vitals and ownership; load an older save without radiation. Inspect consumed object records and task events.
5. Trade with a nearby online partner; verify blocked items, invalid quotes, insufficient funds, full capacity, moving away, cancellation and ownership changes. Check container transfers in both directions.
6. Run workspace regression tests, viewer-feature UI tests and Windows native validation (including GPU rendering). Confirm existing menu/dialog/PDA paths are unchanged.
