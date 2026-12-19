# 0.84.0 — Advanced Inventory, Equipment & Trade Simulation

> Historical note: the unverified passive wear, reinforcement, service and price rules were removed in 0.84.1. See [the corrective audit](inventory-0841.md).

Source-only changes to the independent Rust runtime. No game assets or original scripted upgrade trees are copied.

## Equipment state and economy

- Each durable item's stable ID resolves a fixed-point condition (0–10000) and reinforcement level (0–3). Overrides survive transfer, save and restore. Broken equipment cannot be equipped; reaching zero removes its active slot without deleting the item.
- Every 60 accumulated active simulation seconds, currently equipped durable items receive bounded wear. Default rate is 10 condition points per minute (0.1%); reinforcement reduces abstract wear by 15% per level (rounded up for positive wear). The interval accumulator is transient and resets when a session is restored. This is not a full combat/damage or original equipment degradation model.
- A trader with a service policy may repair a player-owned durable item to full condition or reinforce it up to its configured limit. Reinforcement requires at least 80% condition. Repair costs 30% of base price weighted by missing condition, and reinforcement costs 25% of base price times next level, rounded up. Both use a quote bound to the exact prior state, current provider and item. Validate ownership, reachability, funds and balance limits before transferring the fee. Generic services are enabled for imported traders by default; they are not claims of authored mechanic NPC or upgrade-tree parity.
- Trade prices apply a 20–100% quality factor and remaining-use fraction, preserving merchant buy/sell factors and blocked sections. A merchant may reject low-condition equipment. Independent reinforcement does not artificially inflate trade prices.
- The UI displays condition, reinforcement, remaining uses and available service prices. Durable items never stack; different remaining-use counts stay separate. Service actions recheck the existing live A-Life NPC mapping, online state and line-of-sight/range; container exchange cannot bypass a trader's explicit price confirmation.

## LTX and Lua

- For non-consumable equipment, `use_condition` explicitly enables/disables condition (otherwise equippable definitions are eligible); `condition` supports a normalized initial value. Custom engine settings `xrr_wear_per_minute` (0–1000 points), `xrr_reinforcement_limit` (0–3), `xrr_allow_repair` and `xrr_allow_reinforcement` control the independent model. `buy_item_condition_factor` is read as a normalized lower threshold for merchant purchases.
- Supported consumable effects can use `eat_portions_num` (1–64). Intermediate applications keep the same owner/ID without emitting a consumed transition; the final successful use consumes exactly one item instance. A rejected or no-effect application preserves both vitals and portions. State/portion values are read-only through `xray.object_record` (canonical inventory ID; condition 0–1, reinforcement and remaining_uses). No unverified original Lua mutators or packet condition fields are implemented.
- Optional equipment/portion metadata in native format 2 defaults to empty for older saves. Invalid IDs, duplicates, out-of-range condition/portions and unsupported profile state are rejected before restore. Saves with nonempty new metadata are not guaranteed to load in older binaries; old saves load with configured defaults when definitions remain compatible.

## Deferred validation

1. Compile and run the complete workspace tests, including the eleven new fixtures, and perform native Windows x64 validation.
2. Equip durable equipment, let the simulation tick, inspect condition, repair, reinforce, and verify money and state on repeated/stale/out-of-range actions.
3. Trade and transfer partially used supplies and degraded items; verify prices, identity, equipment ownership and grouping.
4. Save/load new and legacy native format-2 saves; verify invalid metadata does not mutate live state.
5. Check Lua state in a live A-Life session, including offline/online transitions and state after transfers.

No build, tests or shader checks were executed. Existing GitHub Actions configuration is unchanged.
