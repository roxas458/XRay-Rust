# XRay-Rust 0.85.0 — Data-Driven Inventory & Lua Runtime Integration

This source update continues the independent Rust subsystem architecture reviewed in [0.84.1](inventory-0841.md). OpenXRay is an architectural reference, not a linked C++ runtime. The implementation uses the existing mounted LTX resolver, typed Rust inventory, Lua session and A-Life object catalog. No upstream implementation, game script, or proprietary resource contents have been imported.

## Runtime boundaries

- **Inventory:** one authoritative item ID and owner. Modification history is per instance; group alternatives and dependency edges are validated before applying an effect. Effective mass is derived from the ordered installed IDs and used by capacity checks, transfer, restore, grouping and UI. Two supported generic effect fields are explicit replacement mass and explicit condition target; unknown native effect fields are not emulated.
- **Lua:** an explicitly selected and loaded module can return service terms on demand. No automatic callback execution during UI rendering; each transaction requires a user request and confirmation. Lua may inspect the request, selected NPC and inventory snapshot, but the service callback cannot change native story/task state. Lua locals are not transactional; an exceptional or malformed result disables the existing VM according to its established failure policy. Use deterministic trusted adapters.
- **Repair and modification:** providers must explicitly declare a service policy. A quote binds provider, item, section, action, callback, installed IDs, condition, mass, configured effect and terms. On confirmation, the current NPC must still be online, canonical, reachable and unobstructed; the script terms are reevaluated. Rust independently validates the quote, owner, dependency, capacity, condition, funds and merchant balance before committing. A denied, stale, unaffordable or invalid request cannot debit money or apply the effect. No default repair costs or passive wear.
- **A-Life:** inventory holder IDs resolve through the live trader-to-NPC map and the object catalog, not by equating simulation IDs with packet IDs. Offline or unbound NPCs cannot provide live services. A service snapshot prioritizes the selected provider. Existing transfer events remain connected to the story; no new inferred quest triggers.
- **Trade:** an explicit normalized actor–NPC relation resolves the configured hostile/friendly endpoints using independent linear interpolation. The native transaction revalidates the previewed price using the current relation, along with funds, capacity and ownership. Reputation/rank/faction are not treated as relation values. Without a relation, unequal endpoints remain unresolved. Unknown damaged, modified or partial-item prices still do not fall back to guessed values for imported traders.
- **Saves:** format 2 is retained, with optional `installed_upgrades` metadata. Old format-2 records without this field remain readable by design. Restoration validates IDs, graph order, rule availability and effective capacity before replacing live state. Previous binaries using strict unknown-field rejection may not read new saves containing modifications. Reopen with the same configuration; layout/effect compatibility after configuration changes is not guaranteed. The current relation is resolved from the mounted definition or explicitly supplied by a live engine caller; arbitrary runtime relation changes are not persisted.

## Explicit independent adapter contract

These `xrr_*` keys belong to this independent engine and are not represented as original game configuration fields. No provider, callback or gameplay rule is inferred when they are absent. They can be used in an authorized test fixture through the existing LTX resolver.

| Location | Optional field | Meaning |
| --- | --- | --- |
| Provider definition | `xrr_repair_adapter` | Selected `module.function` for repair quotation |
| Provider definition | `xrr_upgrade_provider` | Explicit true/false flag enabling configured modification requests |
| Modification node | `xrr_upgrade_adapter` | Selected `module.function` for the node |
| Referenced effect section | `xrr_mass_grams` | Explicit nonnegative replacement item mass, maximum 1,000,000 grams |
| Referenced effect section | `xrr_condition_target` | Explicit normalized condition target, only for tracked condition |
| Trader definition | `xrr_actor_trade_relation` | Normalized actor relationship, 0 to 1; absent means unknown |

At least one supported effect must be declared to register a modification. Existing graph callback identifiers and arguments are retained as opaque metadata and passed to the adapter; they are not automatically invoked under an assumed calling convention.

A trusted selected Lua adapter receives a table containing canonical item and provider IDs, simulation NPC ID, item section, action, normalized fixed-point condition (0–10000, or absent), effective mass in grams and the ordered installed IDs. For modification requests it also receives the node, effect section, explicitly configured effect fields and authored callback metadata. Return nil or false to deny; return a table with an integer `price` (0–1,000,000,000) to approve. Repair approval additionally requires an integer `condition_target` above current condition and at most 10,000. For modifications the condition target must come from the configuration, not the Lua result. The module must be selected through the existing Lua program mechanism; the new fields do not load or execute arbitrary scripts automatically.

The generic inventory UI shows the configured available requests for the selected item/provider, then the quoted fee and supported effect before confirmation. It is not a reproduction of any proprietary interface.

## Regression and validation status

Source fixtures cover graph dependencies and alternative choices, modifications and effective mass across transfers and saves, stale quotes, capacity, insufficient access, repair targets, invalid saved order, adapter opt-in, Lua return validation, native story write rejection, Lua-to-native modification and explicit online NPC relationship pricing. They have not been executed. The Windows workflow was not changed and there is no automatic build trigger for this release.

Manual validation should compile the workspace, run the regression suite, select a trusted test adapter, inspect the provider/upgrade/relationship diagnostics, request and confirm a quote, check the money and effective mass/condition, save and reload, disconnect the NPC and verify stale requests are rejected. Validate installation data and script ABI before enabling support for any additional fields or callback conventions.

## Remaining compatibility

No exact original repair/upgrade system, full script ABI, original relationship calculation, installation-specific behavior, or runtime equivalence is asserted. Standard mounted configurations lacking explicit supported adapters will not enable these new services by themselves. Generic upgrade dependency semantics, explicit mass/condition replacement and relation interpolation are documented engine contracts, not claims about the proprietary game's exact algorithms. Actual Windows compilation, regressions and interactive testing are still pending.
