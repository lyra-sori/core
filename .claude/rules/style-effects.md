---
paths:
  - "src/sim/{zones,runes}.rs"
  - "src/sim/state/run.rs"
  - "src/sim/world/grants.rs"
  - "src/sim/hit_boxes/{land,hit_sides,swings}.rs"
  - "src/sim/player/{chain,counter,gauge,size,tempo}.rs"
  - "src/sim/{area,counter_fx,down,encore,gauge_fill,hud_views,linger,linger_rune,rune_fire,size,spirit_fx,step_group}_tests.rs"
  - "tests/style_*.rs"
  - "tests/{sweep_rule,press_factor}.rs"
---

# Style effects: what the engine does for a style's kinds

Sources: ADR-SIM-3, ADR-SIM-5, ADR-SIM-9, ADR-SAVE-4. The data rules of the kinds are `weapon-styles.md`; the rules every
combat effect shares are `combat.md`; the bytes are `state-hash.md`.

## Counter, combo end and repeats

- A taken counter pays once, at its first landed combo hit (`player::counter_first_hit`, then `counter_pay`): `refund_evade`
  returns the last spent evade charge; `gauge_fill_pct` adds that share of the gauge's `max`, never past it, ignoring the step's
  `step_cap`; `PlayerCombat::counter_payout` is the owed flag. With no gauge kind the fill is nothing: a style that names a
  `gauge` with a `full_smash` slam (the Foresight capstone) gives the fill a bar; the next B press at a full bar plays the slam.
- Every combo end seen from outside is `player::combo_reset(.., Reset::{Window, Continue})`: it ends the tempo's stacks
  (`tempo_lose`) unless `tempo_carries` (the combo ended on a smash pressed at full stacks, the grant names `carry_at_full`, and
  the reset is a `Continue`: any but the window running out, which always ends them). A carried state is timed by the combo
  window at the root (`window_left`: set at the carry, kept by a root reset, `tempo_lose` at 0, dropped once the stacks are gone).
  The giant trigger's `end_ring` is `player::trigger_ring`, started where the count ends, only if the player is up (a down: none).
- A repeat (`combat::deal_repeats`) has no crit, echo, smash effect or flinch; its side effects are the on-hit runes at its own
  factor; the orb break of the owner's `repeat_breaks_orbs`, read at the deal (`World::repeat_break_of`); and the bleed of its
  stored row (`Repeat.bleed`, fixed when queued: `runes::apply_repeat_bleed`, the status `repeat_bleed`, a damage-over-time status
  of its own that the runes' bleed, `reap` and the spirit's stacks do not see). Every damage-over-time tick is a `Shot.dot` hit
  and never crits or echoes, whatever rune or none applied it.

## Gauge, spirit and size stacks

- Gauge fills are `gauge_from_hits` (a normal step: `per_step`, its `outer_half_pct` bonus paid once a step, `per_hit`, `per_rune`;
  a smash step: `per_smash_hit` up to its `smash_cap`; each step flag cleared at `restart_step`), `gauge_from_damage` and the counter
  payout; the full-gauge smash is spent in `spend_gauge`, which raises the spirit level (`raise_per_smash`) and starts the trigger.
- A spirit level's effects are read from the grant at the use (`World::spirit_of`, `fx`): `rune_cooldown_pct` (`runes.rs`),
  `rune_surge` (`runes::surge_owed`: a rune fire owed to the step's first landed combo hit, spent by `fire_owed`, event
  `RuneFireSpent`), `normal_pull` (stamped at the step's start, `STEP_FLAG_NORMAL_PULL`), `extra_presses` (counted with the encore's
  `wave_presses`), `smash_repeat` (repeats queued after a smash step) and the size effects. A level that falls changes them at once.
- Counter effects, after the payout's evade and gauge: `pull_round` (the regular enemies around the player are drawn in; an elite,
  the boss and its parts resist and take one stagger fill, the boss and its parts never move), `fill_size_stacks`, `clear_bullets`
  (`break_orbs_within`) and `fire_runes` (`runes::fire_all`, last, so a rune the hit just fired is busy and does not fire twice).
- Size stacks (`player/size.rs`, the numbers `World::size_stacks_of`, a spirit level folding in): a landed smash step adds one stack
  at its first hit (`STEP_FLAG_STACK_GIVEN`); a repeat's outer-half hit adds one (`size_from_repeat`); a taken counter can fill them;
  `size_tick` holds them to the level's cap and ends them together; `size_range_pct` widens each box a step builds, the sum of
  range terms held to `MAX_RANGE_PCT`. A weapon without `size_stacks` has none.
- Repeat riders are stored on the queued repeat (`queue_repeats`): `repeat_range_pct` widens a `place` repeat (held to
  `MAX_RANGE_PCT`), `repeat_proc_pct` is its proc factor, `Repeat.stack_given` lets a throw give its size stack once and
  `Repeat.queued` is the tick it was queued; both are saved and hashed.

## Crowd sweep, encore, down kinds, areas

- The crowd sweep (`hit_boxes::land`, `sweep_from_hits`): a player's combo swing records each distinct regular enemy or elite it hits
  in `PlayerState.sweep_hits` (ascending, at most `MAX_SWEEP_COUNT`; emptied at the swing's first boxed active tick) and emits
  `SweepSet` once, when the record reaches the rules' `sweep_min_enemies`. The full-gauge attack, a rune's, a skill's and a downed
  player's swing leave the record as it was.
- The encore (`combat::encore_check`, at the step's last active phase): a step the grant names that set the sweep, or hit the boss
  while it was staggered (`STEP_FLAG_BOSS_STAGGERED`, stamped before the hit's own fill), opens a window and sets it ready
  (`encore_ticks`, `encore_ready`). The first combo started at the root while ready begins `skip_presses` deep (`encore_start`),
  and the window adds speed and `wave_presses`; a down ends it.
- The down kinds: a step named by `knockdown_steps` is stamped `STEP_FLAG_KNOCKDOWN` at its start (`stamp_knockdown`) and its
  hits knock a regular enemy down (`down_hit`, `land_knock_down`) and fill a resisting target's gauge once a hit; a second-hit step
  (`STEP_FLAG_SECOND_HIT`) deals a percent of the swing's damage again on a regular enemy that is down or inside its knockdown's
  window (`stun::exposed`, read before the hit); `down_bonus_pct` replaces the rules' bonus for the style's own hits, folded
  with `vulnerable`. The window is `FoeControl::exposed`: only a knockdown writes it (the fall plus `vulnerable_after` when
  `vulnerable` is on, the longer window stays); a stun's, stagger's or skill's `vulnerable` opens none.
- `smash_damage_pct`: a percent of the swing's damage, written into the swing when it starts with a smash as the last press
  (`strike` in `chain.rs`, `World::down_of`): a combo smash, a charged or held one and the full-gauge attack; taken before the
  press bonus; no state.
- Lingering areas (`zones::open_linger`, `deal_lingers`; `State.lingers`): an attack phase's `linger` node opens one when the phase
  begins, with its numbers fixed then and the style's `area_bonus` applied once. An area is dropped, never replacing an older
  one, at `MAX_LINGERS_ALIVE`, `MAX_LINGERS_PER_OWNER` or the zone cap. It pulses after the repeats and before the hit boxes land:
  damage through `damage::land`, `cuts_orbs`, a pull on regular enemies, the owner's ready runes at `proc_pct`; no combo credit.
  A `place` area outlives a downed owner, a `player` one does not. `opens_with_runes` makes the step owe one rune fire.
- Step flags (`PlayerCombat::step_flags`) hold what is true of one step and are cleared by `restart_step`; a new flag is a bit
  in `MAX_STEP_FLAGS`, never a field.
