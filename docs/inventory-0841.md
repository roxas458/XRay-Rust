# 0.84.1 — OpenXRay Architecture Compliance & Inventory Correction

Source-only corrective update after 0.84.0 (`e9ddbb63c58098fd75640742ef7bc42e7cb2d853`). This is an independent Rust engine, not a C++ wrapper, game-content import, or claim of recreated retail gameplay. No build, test execution, or packaged release in this update.

## Reference audit

The architectural reference was OpenXRay/xray-16, dev snapshot [e973013044fd9afcfa4eb214a811988d14b71a0d](https://github.com/OpenXRay/xray-16/tree/e973013044fd9afcfa4eb214a811988d14b71a0d). Its [license notice](https://github.com/OpenXRay/xray-16/blob/e973013044fd9afcfa4eb214a811988d14b71a0d/License.txt) distinguishes original X-Ray code from MIT-licensed OpenXRay changes/new code. No upstream implementation, game script, art, or configuration contents have been copied into this repository.

| Reference subsystem examined | Rust responsibility | Audit result |
| --- | --- | --- |
| xrGame Inventory / inventory_item | `xray-game::inventory` | Preserve ownership, slot transitions, per-instance condition and transfer validation; remove timer and invented condition-based slot restrictions. Actual lifecycle and condition sources remain partially implemented. |
| xrGame eatable_item | `inventory::profile`, portions and use transaction | Preserve item identity and explicit portion count until consumed; no claim of equivalent effects, timing, spawn state or consumption rules. |
| xrGame trade / trade_parameters | `inventory::retail`, native mount | Merchant direction and explicit condition thresholds retained. No inferred relation or damaged-item/partial-item prices. Dynamic trading behavior remains unresolved. |
| xrGame inventory_upgrade, inventory_upgrade_manager, inventory_upgrade_group, inventory_item_upgrade | `inventory::upgrades` | Separate data topology, effect-section references and callback names from execution. No default tree or predefined modifications. |
| xrGame ui/UIActorMenuUpgrade, ui/UIInventoryUpgradeWnd | UI actions and core service quote boundary | Remove invented upgrade actions; show only explicitly authorized generic repair and metadata status. No proprietary UI reproduction. |
| existing Lua binding | `xray-script::lua::persistent` | Keep independent read-only item metadata; legacy reinforcement has no behavioral authority. Upgrade and repair callback execution is not implemented. |

## Full 0.84.0 file review

All 15 files in the prior change were reviewed by diff and current source:

- `Cargo.toml`, both READMEs: update version and scope; disclose unresolved validation.
- `inventory.rs`, `inventory/maintenance.rs`: remove automatic per-minute wear, reinforcement progression and wear discount, forced unequip/broken-slot restriction, condition and portion value scaling, default repair/upgrade availability and percentage-based repair cost. Preserve per-item metadata, transactional funds and access checks, identity, consumable portions and state restoration.
- `inventory/profile.rs`: retain quote-trimming improvement; no change to earlier effect interpretation.
- `gpu/inventory.rs`: remove periodic wear from the campaign timer; leave existing story and NPC update paths intact.
- `gpu/ui.rs`, `inventory_ui.rs`, `panels.rs`: remove reinforcement action/label and condition-based slot ban, keep explicit repair quote path, show the configured modification count when known.
- `lua/persistent.rs`: keep condition and remaining uses; rename the custom read-only reinforcement field to `legacy_reinforcement` so it cannot be mistaken for an active capability.
- `xray-ui/src/lib.rs`: retain existing format-2 backward-reading fixture.
- `native/inventory.rs`: retain optional LTX condition and portion import, require declared condition use (not slot inference), resolve modification graph metadata, do not install invented services or missing trade policy.
- `docs/CHANGELOG.md`, `docs/inventory-0840.md`: retain historical record and mark the superseded rules.

## New independent runtime boundaries

1. **Condition.** Explicitly enabled per-definition condition tracking uses normalized fixed-point storage. A gameplay caller can supply a bounded condition decrement; reinforcement no longer alters that decrement. No damage/wear algorithm, condition-from-spawn importer, or repair callback is claimed.
2. **Repair.** A generic provider can explicitly authorize a per-definition price and target condition using `install_repair_rule`. Quote checks bind the item, provider, previous state, price and target. Mounted data installs no rules automatically. Invalid, withdrawn, stale, unaffordable or unreachable transactions leave ownership, state and balance unchanged.
3. **Modification data.** Read the mounted item's configuration references, resolve groups and node references, keep effect section names and callback metadata, reject missing, duplicate, cyclic or oversized graphs. Layouts are immutable shared data in inventory; no callback, effect, prerequisite evaluation or installation is performed. Import failures are logged as `XRAY_UPGRADE_UNRESOLVED` and do not prevent inventory loading. The aggregate size is bounded; layout count is reported by `XRAY_UPGRADE_LAYOUTS`.
4. **Trade.** Mounted merchants need a declared trade section and resolved policy. Unequal hostile/friendly factors are not averaged. Missing configuration, unknown state-based prices and ambiguous relationship-dependent quotes are unavailable, not substituted with a synthetic amount. The constant-factor calculation is a bounded compatibility subset, not verified equivalent pricing. The older base/half-price method remains for unbound independent preview/display calls; mounted trader transactions cannot use it.
5. **Format 2.** No new save schema or required fields. Historical reinforcement metadata remains readable within its old validation bounds; it does not affect gameplay. Legacy slot-derived states are preserved without enabling wear. A malformed consumed-item state is rejected. Compatibility is intended, not yet validated by loading actual saves.

## Regression fixtures and manual validation

Added graph reference, callback metadata, duplicate/cycle/missing-reference rejection, explicit condition, disabled default repair, stale/withdrawn quotes, zero-condition slot retention, legacy metadata, and strict trade cases. Existing tests asserting invented formulas have been replaced. The source change has **not** been compiled or executed.

Manual follow-up: compile Windows x64; run accumulated Rust regression tests; inspect actual mounted LTX graph resolution and unresolved log; test restore with 0.84.0 saves; compare the independent engine's behavior on authorized config fixtures; investigate unresolved callback bindings, condition sources and relation-dependent quotes before enabling these operations. There is intentionally no automatic build trigger for this release.

## Remaining work

- Actual condition initialization and authoritative gameplay events.
- Lua interface for evaluating independently supported repair and modification requests and applying data-defined effects transactionally.
- Relation-aware pricing and explicitly supported partial-item economics.
- Complete inventory locations and lifecycle support.
- Actual save, script, renderer and runtime validation. Until these are complete, mounted merchants may offer fewer actionable transactions than before the audit. No equivalence to the original game is asserted.
