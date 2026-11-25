---
globs:
  - "src/expertise.rs"
  - "src/expertise/**"
  - "src/pack/check.rs"
  - "src/sim/{expertise,stacking_tests}.rs"
  - "tests/*style*.rs"
---

# Style kinds

Sources: ADR-SIM-9, ADR-SIM-3, ADR-SAVE-4. The weapon, its levels and the tree: `weapon-tree.md`; mechanics: `combat.md`.

- Style kinds (ADR-SIM-9): the base tree is plain; a play difference comes only from a closed `StyleKind` list
  (`src/expertise.rs`) whose numbers sit in `expertise.json`, bounded by the validator and `pack/check.rs`, at most
  `MAX_LEVEL_KINDS` per level, the stacking kinds once each per level. `breaker`, `spirit`, `counter_bonus`, `combo_tempo_pct`,
  `giant_trigger`, `encore`, `knockdown_steps` and `area_bonus` may be named at every level of a path (`kind_checks.rs`: "the level
  already names ...") and stack in path order, laid over the earlier levels once at world
  build (`spirit_fold`, `counter_fold`, `tempo_fold`, `trigger_fold`, `breaker_folded`):
  - A later level's scalar (`decay_ticks`, `window_ticks`, `max_stacks`, `ticks`) replaces the earlier one; an effect it lists
    replaces the same named effect, one it does not list stays; the flags (`super_armour`, `keep_on_smash`,
    `super_armour_at_full`, `end_ring`, `carry_at_full`) stay on once any level names them. Spirit tables merge by index (entry `i` over level `i + 1`), a longer
    one extending it to `MAX_SPIRIT_LEVEL`; an empty entry changes nothing.
  - A level after one naming the counter, tempo or trigger may list no effects (the tempo need not list `speed_pct`); the first
    naming lists 1 to 6 for the counter bonus, 1 to `MAX_TRIGGER_EFFECTS` (6) for the giant trigger (`hold_move_pct` is 1 to
    `MAX_HOLD_MOVE_PCT` 100) and 1 to `MAX_TEMPO_EFFECTS` (5) for the tempo (with `speed_pct`); the breaker has no empty level: it always lists 1 to 5
    (`stagger_ticks_pct` is its fifth, beside `stagger_pct`, `poise_pct`, `part_break_pct`, `on_stagger_burst`); a spirit always
    lists 1 to `MAX_SPIRIT_LEVEL` entries, each may be empty.
  - Tempo: `max_stacks` never falls along the path and the folded `max_stacks` times `speed_pct` stays within
    `MAX_ATTACK_SPEED_PCT` (800) at every place (`check_tempo_fold`); the fold clamps each number again.
  - Trigger effects: `range_pct`, `smash_pct`, `super_armour`, `rally_pct`, `hold_move_pct` (a player holding the AAA hold moves at
    that percent while the state runs, raised to it, never lowered; the bundled Titan gets the hold from a `replace_step` at
    `titan_trigger_up_2`, so places 2 and 3 have one) and `end_ring` (when the state runs out with the player up, the first
    `active` phase of the style's full-gauge smash plays once in `TRIGGER_RING_SLOT`, free; `World::ring_of`, compiled last so no
    attack index moves; no ring without a gauge `full_smash`; a down plays none).
  - Tempo effects: `speed_pct`, `keep_on_smash`, `super_armour_at_full`, `range_pct_at_full` (every attack the combo starts is
    that percent wider while the stacks are full; `MAX_RANGE_PCT` bounds the sum) and `carry_at_full` (a combo that ends on a
    smash pressed at full stacks leaves them for the next combo; needs `keep_on_smash`, which no check demands; the window
    running out still ends them). A later level naming the tempo repeats `max_stacks`. No tempo or trigger effect adds a state
    field or a hash field (the end ring starts a run in the existing `State.runs`).
  - Grants are read from the recorded style and path (`World::grant_slot`, `weapon_of`, `gauge_of`, `breaker_of`, ...): one bool
    test when no style names the kind, no state or input added; a style change empties the old style's gauge, spirit, counter,
    tempo and trigger state (`tree_pick`). Mechanics: `combat.md`.
- Single kinds: `smash_effect`, `gauge`, `repeat_breaks_orbs`, `repeat_bleed`, `repeat_range_pct`, `repeat_proc_pct`,
  `repeat_size_stack`, `down_bonus_pct` and `smash_damage_pct` (1 to `MAX_PCT`, `sim_version` 2 only, no pack prerequisite)
  once per style path (the repeat ones need a `repeat` at or before their level); `replace_step` once per step per style (distinct steps), `proc_factor` once per step per path,
  `repeat` up to `MAX_STEP_REPEATS` (4) per step per path; `charge_sooner` once per step per path, after the grant that gives the
  step a charge. `charge_sooner` is applied when the world builds the style's weapon (`weapon_with_style`): no state, no hash
  field. `repeat_bleed` is stamped on each queued repeat by the same function and does move state: the repeat's hashed, saved
  `bleed` row (`Repeat.bleed`, savepoint format 12) and the `repeat_bleed` status it puts on foes. `repeat_breaks_orbs` is read
  at the deal (`combat.md`).
- A kind's `step` is a path of presses or a group, `normals` or `smashes` (`StepRef`, `src/expertise/types.rs`), standing for every
  member the tree has: a group counts per member (`MAX_STEP_REPEATS` per member; a kind that puts any member over is refused
  whole, `src/expertise.rs`); no two kinds of a style claim one member.
- The kinds with a pack check each (`check.rs`, `kind_checks.rs`): `repeat_range_pct` (a `place` repeat is widened, 1 to
  `MAX_RANGE_PCT`), `repeat_proc_pct` (the factor of the repeats granted at or before its level), `repeat_size_stack` (needs the base
  tree's `size_stacks`); `encore` (needs the rules' `sweep_min_enemies`); `knockdown_steps` with `vulnerable_after` and
  `second_hit` (lands on a foe down or inside its knockdown's window; need the rules' `down_ticks`, `vulnerable_after` also `vulnerable_pcts.knockdown`; a second-hit step is one of the
  style's knockdown steps); `down_bonus_pct` (needs `down_ticks`); `area_bonus` (at least one field; the weapon must name a
  lingering area; no number takes an area past `MAX_LINGER_TICKS` or the widest shape). All `sim_version` 2 only
  (`Weapon::named_fields`). Effect names only: `gauge` also `per_rune`, `outer_half_pct` (needs `per_step`) and `per_smash_hit`
  (named with `smash_cap`); `spirit` also `raise_per_smash` and the effects `size_stack_cap`, `size_stack_ticks_pct`,
  `size_stacks_per_hit`, `normal_pull`, `rune_cooldown_pct`, `rune_surge`, `extra_presses` and `smash_repeat` (several need the
  base tree's `size_stacks` or `press_factor`); `counter_bonus` also `pull_round`, `fill_size_stacks`, `clear_bullets` and
  `fire_runes`. What the engine does with them: `style-effects.md`.
