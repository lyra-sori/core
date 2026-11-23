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
