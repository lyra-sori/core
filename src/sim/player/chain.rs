//! The combo of the player's tick.

use super::{
    accent_range_pct, beat_bonus_pct, beat_holds, beat_on, begin_hold, begins_hold, charging,
    counter_take, counter_taken, holding, size_range_pct, spend_gauge, spirit_restart,
    tempo_carries, tempo_lose, tempo_on_smash, tempo_range_pct, tempo_speed_pct,
};
use crate::attack::AttackRef;
use crate::event::{DomainEvent, Press};
use crate::id::EntityId;
use crate::input::{self, Input};
use crate::sim::entity::Who;
use crate::sim::state::{ComboState, Dir, PlayerIdx, Pull, Smash, State};
use crate::sim::{World, attacks, levels};
use crate::weapon::{SmashEffect, Step, Weapon};

/// The main character's attack slots: the combo; the stage skill and the effects
/// that attack on their own come with their own.
pub(in crate::sim) const COMBO_SLOT: u8 = 0;

/// The attack slot of the giant trigger's end ring: past the runes' slots (34 to 40) and below
/// the homing missiles' (64 up), so `runes::of_run` takes it for neither.
pub(in crate::sim) const TRIGGER_RING_SLOT: u8 = 41;
/// The attack slot of the full-gauge soundwave a stored release plays with its stored smash
/// (`with_full_gauge`): past the trigger ring's. Runs of it are that soundwave only.
pub(in crate::sim) const FULL_GAUGE_SLOT: u8 = 42;
const _: () = assert!(
    TRIGGER_RING_SLOT as usize
        >= super::super::runes::FIRST_SLOT as usize + crate::rune::Rune::ALL.len()
        && FULL_GAUGE_SLOT > TRIGGER_RING_SLOT
        && FULL_GAUGE_SLOT < super::super::runes::MISSILE_SLOT
);

fn press_of(smash: bool) -> Press {
    if smash { Press::Smash } else { Press::Main }
}

/// The step the combo is at: `None` at the root.
pub(in crate::sim) fn step_at<'a>(main: &'a Weapon, c: &ComboState) -> Option<&'a Step> {
    let mut branches = if c.dash { &main.dash } else { &main.combo };
    let mut step = None;
    for i in 0..c.depth {
        let next = branches.get(c.path >> i & 1 == 1)?;
        branches = &next.next;
        step = Some(next);
    }
    step
}

/// The factor of the combo step `me` is playing for its hits' on-hit runes: none at once when
/// no style names one (`World::has_proc`), and none for a step that has none.
pub(in crate::sim) fn combo_proc(stage: &World, s: &State, me: PlayerIdx) -> Option<u16> {
    if !stage.has_proc {
        return None;
    }
    let weapon = stage.weapon_of(s, me)?;
    step_at(weapon, &s.players[me].combo)?.proc_pct
}

/// The charge level recorded for the combo's step at `index` in `levels` (4 bits a step).
pub(in crate::sim) fn level_of(levels: u32, index: u8) -> u8 {
    (levels >> (4 * u32::from(index)) & 0xf) as u8
}

/// `levels` with the step at `index` recorded as released at `level`.
pub(super) fn with_level(levels: u32, index: u8, level: u8) -> u32 {
    let shift = 4 * u32::from(index);
    levels & !(0xf << shift) | u32::from(level & 0xf) << shift
}

/// Whether the press that reached the current step was `smash`.
pub(in crate::sim) fn last_press_smash(c: &ComboState) -> bool {
    c.depth > 0 && c.path >> (c.depth - 1) & 1 == 1
}

/// The A presses of the combo path before its last step, plus `extra`, held to
/// `MAX_COUNTED_PRESSES`: what a smash's `press_factor` counts. The path holds one bit a press from
/// bit 0 (1 for a smash) and the last bit is the step itself, so only the bits below it count. The
/// combo's own resets (and a dash branch's own root) restart it; `extra` is the one place a later
/// rule adds presses the path does not hold.
pub(in crate::sim) fn counted_presses(c: &ComboState, extra: u32) -> u32 {
    let before = u32::from(c.depth.saturating_sub(1));
    let mask = 1u32.checked_shl(before).map_or(u32::MAX, |m| m - 1);
    let a_presses = before - (c.path & mask).count_ones();
    a_presses
        .saturating_add(extra)
        .min(crate::expertise::MAX_COUNTED_PRESSES)
}

/// The presses a smash's counted presses gain beyond the path's, read when the attack starts: the
/// spirit level's `extra_presses` and the encore's `wave_presses` while its window runs, one sum.
/// The sum is held by `counted_presses`.
pub(in crate::sim) fn extra_counted_presses(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    spirit_presses(stage, s, me).saturating_add(encore_presses(stage, s, me))
}

/// The presses the encore's window adds to a smash's counted presses (`wave_presses`), 0 outside
/// the window and where none is named.
fn encore_presses(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if !stage.has_encore || s.players[me].combat.encore_ticks == 0 {
        return 0;
    }
    stage.encore_of(s, me).map_or(0, |g| g.wave_presses)
}

/// The presses the spirit level `me` has now adds to a smash's counted presses (`extra_presses`),
/// 0 without a spirit.
fn spirit_presses(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if !stage.has_spirit {
        return 0;
    }
    let level = s.players[me].combat.spirit_level;
    stage
        .spirit_of(s, me)
        .and_then(|g| g.fx(level))
        .map_or(0, |fx| fx.extra_presses)
}

/// Back to the root, reported if the combo was anywhere else. A combo with a press by hand
/// becomes the auto combo, unless it began in the dash branch.
fn reset(c: &mut ComboState, events: &mut Vec<DomainEvent>) {
    if c.depth > 0 {
        events.push(DomainEvent::ComboReset);
        if c.hand && !c.dash {
            c.auto_path = c.path;
            c.auto_depth = c.depth;
            c.auto_levels = c.levels;
        }
    }
    c.levels = 0;
    c.charge_auto = false;
    c.hand = false;
    c.path = 0;
    c.depth = 0;
    c.dash = false;
    c.window_left = 0;
    c.released = false;
}

/// Which kind of end a `combo_reset` is: the combo window running out ends the tempo's carry,
/// every other reset may keep it (`tempo_carries`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reset {
    /// The window after the last step ran out.
    Window,
    /// A press that does not continue the combo, auto's restart, an evade, a broken charge, or the
    /// end of a stored release's step (it has no window to run out).
    Continue,
}

/// Back to the root through `reset`, for every caller that has the whole world: the one place the
/// combo's end is seen from outside the combo (ADR-SIM-9). A combo that was mid-combo ends the
/// tempo's stacks, unless it ended on a smash pressed at full stacks and the tempo names
/// `carry_at_full` and the reset is not a window running out (a stored release's end is not): then
/// they stand for the next combo, for one combo window. The reset restarts `window_left` at the
/// weapon's `window_ticks` (a reset at the root keeps the running one, so a second evade does not
/// restart it), and `combo` ends them when it runs out at the root. The carry of a broken charge or hold runs one tick longer
/// than the evade path: the `running` re-set in `combo` gives a fresh window on the next tick.
pub(super) fn combo_reset(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    kind: Reset,
    events: &mut Vec<DomainEvent>,
) {
    // A reset at the root changes nothing: only a combo that was somewhere else ends the stacks.
    let mid_combo = s.players[me].combo.depth > 0;
    // Read before `reset`, which clears the path and depth the smash test needs.
    let carry = mid_combo && kind == Reset::Continue && tempo_carries(stage, s, me);
    // At the root a running `window_left` is the carry's timer: `reset` zeroes it, so it is kept.
    let carried = if mid_combo {
        0
    } else {
        s.players[me].combo.window_left
    };
    reset(&mut s.players[me].combo, events);
    s.players[me].combo.window_left = carried;
    if carry {
        // The carry's timer is the combo window, counted from this reset.
        s.players[me].combo.window_left =
            stage.weapon_of(s, me).map_or(0, |main| main.window_ticks);
    }
    if mid_combo && !carry {
        tempo_lose(stage, s, me, events);
    }
}

/// One tick of the combo: see the module's description.
pub(super) fn combo(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    main: &Weapon,
    input: Input,
    pressed: u8,
    events: &mut Vec<DomainEvent>,
) {
    if let Some(ticks) = s.players[me].combo.charge {
        charging(stage, s, me, main, input, pressed, ticks, events);
        return;
    }
    if let Some(ticks) = s.players[me].combo.hold {
        holding(stage, s, me, main, input, pressed, ticks, events);
        return;
    }
    if let Some(press) = press_of_pressed(pressed) {
        s.players[me].combo.buffered = Some(press);
    }
    let me_id = s.id_of(Who::Player(me));
    let busy = attacks::busy(s, me_id, COMBO_SLOT);
    // A held step holds where its recovery would begin, unless a buffered press takes its next
    // step first.
    if busy
        && attacks::hold_ready(stage, s, me_id, COMBO_SLOT)
        && begins_hold(main, &s.players[me].combo, input)
    {
        begin_hold(stage, s, me, main, input, events);
        return;
    }
    if s.players[me].combo.running && !busy {
        s.players[me].combo.running = false;
        // A stored release ends the combo: no window, so the next press starts from the root.
        s.players[me].combo.window_left =
            if s.players[me].combat.step_flags & crate::limits::STEP_FLAG_STORED_RELEASE != 0 {
                0
            } else {
                main.window_ticks
            };
    }
    // The window counts the ticks after the step on which a press continues the combo; once
    // they are used up, the combo is back at the root before this tick's press.
    if !busy && s.players[me].combo.depth > 0 && s.players[me].combo.window_left == 0 {
        // A stored release ends like a smash finisher, so a carried tempo keeps its stacks; the
        // window running out is the only end that does not.
        let kind = if s.players[me].combat.step_flags & crate::limits::STEP_FLAG_STORED_RELEASE != 0
        {
            Reset::Continue
        } else {
            Reset::Window
        };
        combo_reset(stage, s, me, kind, events);
    }
    // A press inside the beat's snap waits for it, whoever pressed (the buffered press stays
    // buffered, auto's comes again), and the combo's window is held meanwhile: no tick below
    // is spent on it.
    if stage.has_beat
        && (s.players[me].combo.buffered.is_some()
            || auto_press(&s.players[me].combo, input, auto_target(s, me)).is_some())
        && beat_holds(stage, s, me)
    {
        return;
    }
    let c = s.players[me].combo;
    let (smash, by_hand) = match (c.buffered, auto_press(&c, input, auto_target(s, me))) {
        (Some(smash), _) => (smash, true),
        (None, Some(Auto::Next(smash))) => (smash, false),
        (None, Some(Auto::Again)) if !busy => {
            combo_reset(stage, s, me, Reset::Continue, events);
            (c.auto_path & 1 == 1, false)
        }
        _ => {
            if !busy && c.depth > 0 {
                s.players[me].combo.window_left -= 1;
            } else if !busy && c.window_left > 0 {
                // At the root a running window is a carry's timer (`combo_reset`): it ends the
                // stacks when it runs out, and a window with no stacks left is dropped.
                let left = if s.players[me].combat.combo_tempo == 0 {
                    0
                } else {
                    c.window_left - 1
                };
                s.players[me].combo.window_left = left;
                if left == 0 {
                    tempo_lose(stage, s, me, events);
                }
            }
            return;
        }
    };
    if !busy {
        take_step(stage, s, me, main, smash, by_hand, input, events);
        return;
    }
    let next = step_at(main, &c).is_some_and(|st| st.next.get(smash).is_some());
    if next && attacks::in_end_recovery(stage, s, me_id, COMBO_SLOT) {
        attacks::end_run(stage, s, me_id, COMBO_SLOT);
        take_step(stage, s, me, main, smash, by_hand, input, events);
    }
}

/// The press `pressed` holds, `main` first: `Some(true)` for `smash`.
pub(super) fn press_of_pressed(pressed: u8) -> Option<bool> {
    if pressed & input::MAIN != 0 {
        Some(false)
    } else if pressed & input::SMASH != 0 {
        Some(true)
    } else {
        None
    }
}

/// What auto mode presses this tick.
enum Auto {
    /// The next press of the auto combo, `true` for `smash`, taken as a buffered press would be.
    Next(bool),
    /// The auto combo again from the root, once the current step has run out.
    Again,
}

/// Whether auto mode has a target to press at: none while its player rides (auto never rides, and
/// a ride held by hand stops it as a hand combo does).
fn auto_target(s: &State, me: PlayerIdx) -> bool {
    s.players[me].target.is_some() && s.players[me].combat.ride_left == 0
}

/// Auto mode's press: none while `auto` is off, with no target, an empty auto combo or a press
/// by hand in the combo; the next press while the combo is on the auto combo's path short of
/// its end; otherwise the auto combo again from the root.
fn auto_press(c: &ComboState, input: Input, target: bool) -> Option<Auto> {
    if !input.auto || !target || c.hand || c.auto_depth == 0 {
        return None;
    }
    // Both depths are at most the tree's depth (`MAX_COMBO_DEPTH`), well short of 32.
    let mask = (1u32 << c.depth) - 1;
    if !c.dash && c.depth < c.auto_depth && c.path & mask == c.auto_path & mask {
        Some(Auto::Next(c.auto_path >> c.depth & 1 == 1))
    } else {
        Some(Auto::Again)
    }
}

/// The combo a run starts with: at the root, with the weapon's A chain as the auto combo,
/// `main` pressed from the root until a step has no next step for it.
pub(in crate::sim) fn initial_combo(stage: &World) -> ComboState {
    let mut depth = 0u8;
    if let Some(main) = stage.weapon() {
        let mut step = main.combo.get(false);
        while let Some(st) = step {
            depth = depth.saturating_add(1);
            step = st.next.get(false);
        }
    }
    ComboState {
        auto_depth: depth,
        ..ComboState::default()
    }
}

/// The press `smash`, buffered `by_hand` or auto mode's, takes its step: the next one from where
/// the combo is, or else the first from the root, in the dash branch while a dash-strike may
/// start and it has one (by hand only). Auto mode's step charges only to its recorded level and faces the target.
#[allow(clippy::too_many_arguments)]
fn take_step(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    main: &Weapon,
    smash: bool,
    by_hand: bool,
    input: Input,
    events: &mut Vec<DomainEvent>,
) {
    s.players[me].combo.buffered = None;
    s.players[me].combo.released = false;
    let onward = step_at(main, &s.players[me].combo).is_some_and(|st| st.next.get(smash).is_some());
    // A stored release: the oldest slot's step, played at once by a lone B by hand from neutral.
    let mut release = false;
    if !onward {
        // Read before the reset, which `!onward` also runs in the middle of a combo.
        let at_root = s.players[me].combo.depth == 0;
        combo_reset(stage, s, me, Reset::Continue, events);
        let c = &mut s.players[me].combo;
        c.dash = by_hand && c.dash_strike_left > 0 && main.dash.get(smash).is_some();
        // The evade attack ends the ride it was pressed in.
        let dash = c.dash;
        if dash {
            super::stop_ride(s, me);
        }
        let c = &mut s.players[me].combo;
        if !c.dash && main.combo.get(smash).is_none() {
            return;
        }
        release = at_root
            && smash
            && by_hand
            && !c.dash
            && stage.has_stored
            && release_slot(stage, s, me, main);
    }
    // The release comes before the encore, which stays ready; otherwise the encore: the first
    // combo started while it is ready begins `skip_presses` deep, and the press may differ (auto
    // mode's, along its recorded path).
    let smash = if release {
        release_start(s, me)
    } else if !onward && stage.has_encore && s.players[me].combat.encore_ready == 1 {
        encore_start(stage, s, me, main, smash, by_hand).unwrap_or(smash)
    } else {
        smash
    };
    let c = &mut s.players[me].combo;
    // A released step is no press by hand: the auto combo never takes the stored path.
    c.hand |= by_hand && !release;
    c.path |= u32::from(smash) << c.depth;
    // A step auto mode plays carries the level the auto combo records for it; a
    // press by hand starts at 0 and records its release.
    let level = if by_hand {
        0
    } else {
        level_of(c.auto_levels, c.depth)
    };
    c.levels = with_level(c.levels, c.depth, level);
    c.depth += 1;
    c.window_left = 0;
    events.push(DomainEvent::ComboStep {
        press: press_of(smash),
        depth: c.depth,
    });
    let first_dash = !onward && c.dash;
    let Some(step) = step_at(main, c) else {
        return;
    };
    if stage.has_counter_bonus {
        counter_take(stage, s, me, first_dash, events);
    }
    // A new step starts its fill, its flags and its owed rune fire again (the step cap,
    // ADR-SIM-5), whatever the pack names.
    s.players[me].combat.restart_step();
    if !smash && stage.has_spirit {
        stamp_normal_pull(stage, s, me);
    }
    if smash && stage.has_spirit {
        // Every smash step restarts a raised level's countdown (the raise below sets it too).
        spirit_restart(stage, s, me);
    }
    // The level before the gauge's spend: the surge asks whether the press raised it.
    let level_before = s.players[me].combat.spirit_level;
    // A release at a full gauge spends into the side slot and goes on to play its stored smash.
    let slot = if release { FULL_GAUGE_SLOT } else { COMBO_SLOT };
    let spent = smash
        && stage.has_gauge
        && spend_gauge(stage, s, me, input.assist || !by_hand, slot, events);
    let joined = release && spent;
    // After the spend, whose `restart_step()` would wipe an earlier stamp.
    if stage.has_spirit {
        crate::sim::runes::surge_owed(stage, s, me, level_before);
    }
    // Likewise after it: the full-gauge attack is no knockdown step (the stored smash is).
    if (!spent || joined) && stage.has_down_grant {
        stamp_knockdown(stage, s, me);
    }
    // The beat's stamp too: a step the full-gauge spend played was stamped inside it.
    if !spent && stage.has_beat {
        stamp_beat(stage, s, me);
    }
    // The full-gauge attack is not the stored smash: a spent finishing press stores nothing, and
    // a release stores nothing: it empties its slot.
    if release {
        stamp_release(s, me);
    } else if !spent && stage.has_stored {
        stamp_stored(stage, s, me);
    }
    if spent && !joined {
        if smash {
            tempo_on_smash(stage, s, me, events);
        }
        return;
    }
    // A released step plays its attack as a plain press: no charge, no hold.
    let held = by_hand && !release && if smash { input.smash } else { input.main };
    // Auto mode charges a step to the level recorded for it, with no button.
    let auto_level = step.charge.as_ref().filter(|_| !by_hand).map_or(0, |_| {
        level_of(s.players[me].combo.levels, s.players[me].combo.depth - 1)
    });
    if step.charge.is_some() && (held || auto_level > 0) {
        s.players[me].combo.charge = Some(0);
        s.players[me].combo.charge_auto = !held;
        if smash {
            tempo_on_smash(stage, s, me, events);
        }
    } else {
        strike(
            stage,
            s,
            me,
            &step.attack,
            0,
            input.assist || !by_hand,
            events,
        );
        if smash {
            tempo_on_smash(stage, s, me, events);
        }
    }
}

/// A combo that starts at the root while the encore is ready starts as though `skip_presses` A
/// presses had been taken: the combo is put at that depth with the path of A presses, and the
/// press that follows plays the step there. Returns the press the step is, `None` for a start the
/// tree or the encore cannot play (a dash-branch start, a step missing at that depth, an auto
/// combo whose recorded path does not start with the skipped presses): that start is plain and the
/// encore stays ready. The auto press at the root is the auto path's bit 0, but the step played
/// is at depth `skip`, so a press that is not by hand is the path's bit `skip`. Cold: one `bool`
/// and one flag test in `take_step`.
#[inline(never)]
fn encore_start(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    main: &Weapon,
    smash: bool,
    by_hand: bool,
) -> Option<bool> {
    let skip = stage.encore_of(s, me)?.skip_presses;
    let c = &mut s.players[me].combo;
    if c.dash {
        return None;
    }
    let press = if by_hand {
        smash
    } else {
        let low = (1u32 << skip) - 1;
        if c.auto_path & low != 0 || c.auto_depth <= skip {
            return None;
        }
        c.auto_path >> skip & 1 == 1
    };
    // The tree has the skipped presses and the step the press reaches after them.
    let mut branches = &main.combo;
    for _ in 0..skip {
        branches = &branches.get(false)?.next;
    }
    branches.get(press)?;
    c.depth = skip;
    c.path = 0;
    c.levels = 0;
    s.players[me].combat.encore_ready = 0;
    Some(press)
}

/// The current step's attack starts in the combo slot along the facing, at the
/// stage's attack stat, faster by the attack speed, wider by the range rewards and the
/// expertise range options taken (at most `MAX_RANGE_PCT` in all), with
/// `bonus_pct` and, for a combo part, the Sub weapon's pull. When it `aim`s and there is a target, the facing first turns to it
///.
pub(super) fn strike(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    attack: &AttackRef,
    bonus_pct: u32,
    aim: bool,
    events: &mut Vec<DomainEvent>,
) {
    strike_in(stage, s, me, COMBO_SLOT, attack, bonus_pct, aim, events);
}

/// `strike` in `slot`: only a start in the combo slot is the running combo step.
#[allow(clippy::too_many_arguments)]
pub(super) fn strike_in(
    stage: &World,
    s: &mut State,
    me: PlayerIdx,
    slot: u8,
    attack: &AttackRef,
    bonus_pct: u32,
    aim: bool,
    events: &mut Vec<DomainEvent>,
) {
    if aim {
        if let Some(dir) = s.players[me].target.and_then(|t| toward(s, me, t)) {
            s.players[me].facing = dir;
        }
    }
    let smash = if last_press_smash(&s.players[me].combo) {
        stage
            .weapon_of(s, me)
            .and_then(|w| w.smash.as_ref())
            .and_then(|effect| match *effect {
                SmashEffect::Pull { distance, ticks } => Some(Smash::Pull(Pull {
                    distance: distance.0,
                    ticks,
                })),
                SmashEffect::Knockback { distance, ticks } => Some(Smash::Knockback(Pull {
                    distance: distance.0,
                    ticks,
                })),
                SmashEffect::Bleed {} => Some(Smash::Bleed),
                SmashEffect::Stun { ticks } => Some(Smash::Stun { ticks }),
                SmashEffect::Reap { stacks, boss_pct } => Some(Smash::Reap { stacks, boss_pct }),
                // Dormant (ADR-SIM-9 point 5): no `Smash` state carries them, so the swing has no
                // smash effect; the pack check refuses a pack that names either until its rule
                // ships.
                SmashEffect::Harvest {} | SmashEffect::ApplyRow { .. } => None,
            })
    } else {
        None
    };
    let (mut bonus_pct, mut range_pct) = (bonus_pct, levels::range_pct(s, me));
    if last_press_smash(&s.players[me].combo) {
        // Additive, as every smash bonus is; the term is held to `MAX_PCT` (ADR-SVC-1).
        let factor = stage.weapon_of(s, me).and_then(|w| w.press_factor);
        if let Some(f) = factor {
            let counted =
                counted_presses(&s.players[me].combo, extra_counted_presses(stage, s, me));
            let added = f
                .pct_per_press
                .saturating_mul(counted)
                .min(crate::limits::MAX_PCT);
            bonus_pct = bonus_pct.saturating_add(added);
        }
    }
    if stage.has_spirit {
        let level = s.players[me].combat.spirit_level;
        if let Some(fx) = stage.spirit_of(s, me).and_then(|g| g.fx(level)) {
            bonus_pct = bonus_pct.saturating_add(fx.damage_pct);
            range_pct = range_pct.saturating_add(fx.range_pct);
        }
    }
    // The Staff's crescendo widens a combo smash's boxes; the sum of range terms is held where
    // the box is built.
    if let Some(held) = crescendo_held(stage, s, me) {
        range_pct = range_pct.saturating_add(held.burst_pct);
    }
    if let Some(fx) = counter_taken(stage, s, me) {
        bonus_pct = bonus_pct.saturating_add(fx.damage_pct);
    }
    // An on-beat step's hits all carry the beat's percent, fixed as the attack starts.
    if stage.has_beat {
        bonus_pct = bonus_pct.saturating_add(beat_bonus_pct(stage, s, me));
    }
    // An accent step's attack starts wider (the sum of range terms is held where the box is built).
    if stage.has_accent {
        range_pct = range_pct.saturating_add(accent_range_pct(stage, s, me));
    }
    if stage.has_trigger && s.players[me].combat.giant_trigger > 0 {
        // Fixed when the attack starts, as the spirit's and the counter's are.
        if let Some(g) = stage.trigger_of(s, me) {
            range_pct = range_pct.saturating_add(g.range_pct);
            if last_press_smash(&s.players[me].combo) {
                bonus_pct = bonus_pct.saturating_add(g.smash_pct);
            }
        }
    }
    // Read when the attack starts, as the speed is: full stacks widen this attack.
    range_pct = range_pct.saturating_add(tempo_range_pct(stage, s, me));
    // The size stacks held widen every box this step builds, read now like the terms above.
    range_pct = range_pct.saturating_add(size_range_pct(stage, s, me));
    // The style's smash damage percent: fixed as the swing starts, like the spirit's and the
    // counter's bonuses, and only on a combo smash (a normal, a release and the full-gauge spend
    // keep the plain damage).
    let damage_pct = if stage.has_down_grant && last_press_smash(&s.players[me].combo) {
        stage.down_of(s, me).and_then(|g| g.smash_pct)
    } else {
        None
    };
    let strike = attacks::Strike {
        bonus_pct,
        speed_pct: style_speed_pct(stage, s, me),
        range_pct,
        smash,
        damage_pct,
    };
    let facing = s.players[me].facing;
    let damage = levels::attack(s, me, stage.player.atk);
    let started = attacks::start_player(stage, s, me, slot, facing, attack, damage, strike, events);
    if slot == COMBO_SLOT {
        s.players[me].combo.running = started;
    }
}

/// The totals of the Staff's crescendo for player `me`'s combo smash: the style's per-press
/// numbers times the A presses of the combo path (the spirit's and the encore's extra presses are
/// not counted), each held to its cap. None for a normal step, a style with no crescendo and a
/// run that names none (one bool test).
pub(in crate::sim) fn crescendo_held(
    stage: &World,
    s: &State,
    me: PlayerIdx,
) -> Option<crate::sim::world::CrescendoGrant> {
    let combo = &s.players[me].combo;
    if !last_press_smash(combo) {
        return None;
    }
    let grant = stage.starfall_of(s, me)?.crescendo?;
    Some(grant.held_at(counted_presses(combo, 0)))
}

/// The attack speed percent a step starts with: the levels' own, plus the style's terms under the
/// run's cap (the tempo's stacks, the encore's window and the running giant trigger's
/// `speed_pct`, all as held when the attack starts, ADR-SIM-9); the levels' alone when no style
/// names any.
fn style_speed_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if stage.has_tempo || stage.has_encore || stage.has_trigger || stage.songs().is_some() {
        let styled = tempo_speed_pct(stage, s, me)
            .saturating_add(encore_speed_pct(stage, s, me))
            .saturating_add(super::gauge::trigger_speed_pct(stage, s, me))
            .saturating_add(super::speed_pct(stage, s, me));
        crate::run_stats::capped_attack_speed_pct(
            levels::attack_speed(s, me).saturating_add(styled),
            s.max_attack_speed_pct,
        )
    } else {
        levels::attack_speed(s, me)
    }
}

/// The attack speed percent the encore's window adds while it runs, 0 outside it.
fn encore_speed_pct(stage: &World, s: &State, me: PlayerIdx) -> u32 {
    if !stage.has_encore || s.players[me].combat.encore_ticks == 0 {
        return 0;
    }
    stage.encore_of(s, me).map_or(0, |g| g.speed_pct)
}

/// The direction from the main character to the entity `target`, if it is there and not on
/// the main character's centre.
pub(in crate::sim) fn toward(s: &State, me: PlayerIdx, target: EntityId) -> Option<Dir> {
    let to = s.at(s.find(target)?);
    let from = s.players[me].at;
    let (dx, dy) = (
        i64::from(to.x.0) - i64::from(from.x.0),
        i64::from(to.y.0) - i64::from(from.y.0),
    );
    (dx != 0 || dy != 0).then(|| attacks::normalize(dx, dy))
}

/// The presses of `path` from the root, `depth` of them.
fn presses_of(path: u32, depth: u8) -> Vec<Press> {
    (0..depth).map(|i| press_of(path >> i & 1 == 1)).collect()
}

/// The combo's view for the snapshot: the presses from the root, whether it began in the dash
/// branch, the buffered press, the window's ticks left and the auto combo.
pub(crate) fn combo_view(
    s: &State,
    me: PlayerIdx,
) -> (Vec<Press>, bool, Option<Press>, u32, Vec<Press>) {
    let c = &s.players[me].combo;
    (
        presses_of(c.path, c.depth),
        c.dash,
        c.buffered.map(press_of),
        c.window_left,
        presses_of(c.auto_path, c.auto_depth),
    )
}

/// A normal step of a player whose spirit level names `normal_pull` starts with the step's pull
/// bit set: the step's hits pull, whatever the level does before the step ends. The next step
/// reads the level again (`restart_step` cleared the bit).
fn stamp_normal_pull(stage: &World, s: &mut State, me: PlayerIdx) {
    let level = s.players[me].combat.spirit_level;
    if stage
        .spirit_of(s, me)
        .and_then(|g| g.fx(level))
        .is_some_and(|fx| fx.normal_pull.is_some())
    {
        s.players[me].combat.step_flags |= crate::limits::STEP_FLAG_NORMAL_PULL;
    }
}

/// The step just taken starts on the beat: stamps `STEP_FLAG_ON_BEAT`, counts it toward the
/// accent and, at the `every`-th, stamps `STEP_FLAG_ACCENT` and starts the count over. The
/// next step's `restart_step()` clears both. Cold: the caller has checked `World::has_beat`.
#[inline(never)]
pub(super) fn stamp_beat(stage: &World, s: &mut State, me: PlayerIdx) {
    if !beat_on(stage, s, me) {
        return;
    }
    let every = stage.accent_of(s, me).map(|a| a.every);
    let c = &mut s.players[me].combat;
    c.step_flags |= crate::limits::STEP_FLAG_ON_BEAT;
    let Some(every) = every else {
        return;
    };
    // The count is held to the cap where it is read, so a hand-built one never overflows.
    c.accent_count = c
        .accent_count
        .saturating_add(1)
        .min(crate::limits::MAX_ACCENT_EVERY);
    if c.accent_count >= every {
        c.step_flags |= crate::limits::STEP_FLAG_ACCENT;
        c.accent_count = 0;
    }
}

/// The step just taken completes the path the style's stored finisher names, outside the dash
/// branch: its path and depth go to the back of the player's own slots, and with every place
/// full the oldest goes first. Read at the press, not at the end of the attack. Cold: the caller
/// has checked `World::has_stored`.
#[inline(never)]
pub(in crate::sim) fn stamp_stored(stage: &World, s: &mut State, me: PlayerIdx) {
    let Some(grant) = stage.stored_of(s, me).copied() else {
        return;
    };
    let p = &mut s.players[me];
    if p.combo.dash || p.combo.path != grant.path || p.combo.depth != grant.depth {
        return;
    }
    store_step(&mut p.stored, &grant);
}

/// The grant's step goes to the back of `list`; with every place full the oldest goes first. The
/// places are the grant's `slots`, held to 1 and to the list's own capacity again here (a
/// hand-built grant never overflows it), and a hand-built or loaded list longer than that is
/// trimmed to the one free place.
pub(in crate::sim) fn store_step(
    list: &mut crate::inline::InlineVec<
        crate::sim::state::StoredStep,
        { crate::limits::MAX_STORED_SLOTS as usize },
    >,
    grant: &crate::sim::world::StoredGrant,
) {
    let places = usize::from(grant.slots).clamp(1, usize::from(crate::limits::MAX_STORED_SLOTS));
    while !list.is_empty() && list.len() >= places {
        list.remove(0);
    }
    list.push(crate::sim::state::StoredStep {
        path: grant.path,
        depth: grant.depth,
        song: 0,
    });
}

/// Whether the front slot can be released now: there is one, the weapon's tree has its step, and
/// the gauge does not spend, or spends into the release (`with_full_gauge`, the side slot free):
/// otherwise a lone B at a full gauge plays the full-gauge attack and keeps the slot. Cold: the
/// caller has checked `World::has_stored` and the press.
#[inline(never)]
fn release_slot(stage: &World, s: &State, me: PlayerIdx, main: &Weapon) -> bool {
    if stage.has_gauge
        && super::gauge::gauge_full(stage, s, me)
        && !(super::gauge::joins_full_gauge(stage, s, me)
            && !attacks::busy(s, s.id_of(Who::Player(me)), FULL_GAUGE_SLOT))
    {
        return false;
    }
    let Some(front) = s.players[me].stored.first() else {
        return false;
    };
    let probe = ComboState {
        path: front.path,
        depth: front.depth,
        ..ComboState::default()
    };
    step_at(main, &probe).is_some()
}

/// Puts the combo one press short of the front slot's step, as `encore_start` puts it, and
/// returns the press the step is (its last bit): the take goes on from there.
#[inline(never)]
fn release_start(s: &mut State, me: PlayerIdx) -> bool {
    let front = s.players[me].stored[0];
    let c = &mut s.players[me].combo;
    let below = front.depth - 1;
    c.depth = below;
    c.path = front.path & ((1u32 << below) - 1);
    c.levels = 0;
    front.path >> below & 1 == 1
}

/// The step just taken is the stored release: stamps `STEP_FLAG_STORED_RELEASE`, empties the slot
/// it played and lets no hold begin. The next step's `restart_step()` clears the bit.
#[inline(never)]
fn stamp_release(s: &mut State, me: PlayerIdx) {
    let p = &mut s.players[me];
    p.combat.step_flags |= crate::limits::STEP_FLAG_STORED_RELEASE;
    p.combo.released = true;
    p.stored.remove(0);
}

/// The player's stored steps go: a down and a change of style empty them. Cold: the callers have
/// checked `World::has_stored`.
#[inline(never)]
pub(in crate::sim) fn stored_clear(p: &mut crate::sim::state::PlayerState) {
    p.stored.clear();
}

/// The step just taken is one of the style's knockdown steps, or its second-hit steps: stamps
/// `STEP_FLAG_KNOCKDOWN` and `STEP_FLAG_SECOND_HIT`, which the step's hits read and the next
/// step's `restart_step()` clears. Cold: the caller has checked
/// `World::has_down_grant`.
#[inline(never)]
fn stamp_knockdown(stage: &World, s: &mut State, me: PlayerIdx) {
    let Some(grant) = stage.down_of(s, me) else {
        return;
    };
    let c = &s.players[me].combo;
    let named = |steps: &[crate::expertise::StepRef]| {
        steps.iter().any(|r| r.names(c.path, c.depth, c.dash))
    };
    let mut flags = 0;
    if named(&grant.steps) {
        flags |= crate::limits::STEP_FLAG_KNOCKDOWN;
    }
    if named(&grant.second_hit_steps) {
        flags |= crate::limits::STEP_FLAG_SECOND_HIT;
    }
    s.players[me].combat.step_flags |= flags;
}

#[cfg(test)]
mod press_tests {
    use super::*;

    /// A combo at `depth` along `path` (bit 0 first, 1 for a smash).
    fn at(path: u32, depth: u8) -> ComboState {
        ComboState {
            path,
            depth,
            ..ComboState::default()
        }
    }

    #[test]
    fn the_count_is_the_a_presses_before_the_smash() {
        // B from the root: no press before it.
        assert_eq!(counted_presses(&at(0b1, 1), 0), 0);
        // AAAAAB: five.
        assert_eq!(counted_presses(&at(0b100000, 6), 0), 5);
        // A smash earlier in the path is no A press.
        assert_eq!(counted_presses(&at(0b10_0010, 6), 0), 4);
        // The root, before any press.
        assert_eq!(counted_presses(&at(0, 0), 0), 0);
    }

    #[test]
    fn the_count_is_held_to_the_cap_and_takes_extra_presses() {
        assert_eq!(counted_presses(&at(0, 20), 0), 16);
        assert_eq!(counted_presses(&at(0b100000, 6), 3), 8);
        assert_eq!(counted_presses(&at(0b100000, 6), u32::MAX), 16);
    }
}
