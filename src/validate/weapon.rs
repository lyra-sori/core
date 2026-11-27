//! The weapon checks: references, branches, holds, smashes, charges and the evade.

use super::Ctx;
use super::limits::*;
use crate::attack::{AttackRef, PhaseKind};
use crate::presets;
use crate::registry::{self, Kind};
use crate::stage::Evade;
use crate::weapon::{Branches, Charge, Hold, SmashEffect, Weapon, WeaponRef};

/// What is wrong with a tree ID that is not well formed.
pub(crate) const TREE_ID_PROBLEM: &str =
    "not a valid ID (lowercase snake_case, at most 32 characters)";

/// A song's path, ticks, percent and the most that percent may be.
type SongRow<'s> = (&'s crate::expertise::StepRef, u32, u32, u32);

impl<'a> Ctx<'a> {
    /// A weapon preset's ID, or an inline weapon checked by `inline`.
    pub(super) fn weapon_ref<W>(&mut self, w: &WeaponRef<W>, inline: impl FnOnce(&mut Self, &W)) {
        match w {
            WeaponRef::Preset { id, tree } => self.key("preset", |c| {
                c.content_id("id", id, Kind::Weapon);
                // Whether the weapon has that tree is the weapons file's to say: the run checks
                // it against its own content (`World::new`).
                if tree
                    .as_ref()
                    .is_some_and(|t| !registry::is_well_formed(t.as_str()))
                {
                    c.key("tree", |c| c.fail(TREE_ID_PROBLEM));
                }
            }),
            WeaponRef::Inline(w) => self.key("inline", |c| inline(c, w)),
        }
    }

    /// A stage's inline weapon: `weapon`, then each decided optional field it names needs a
    /// `sim_version` that reads it (2: the frozen rules ignore it).
    pub(super) fn stage_weapon(&mut self, w: &Weapon) {
        self.weapon(w);
        // A stage file is untrusted data: an effect whose rule has not shipped would do nothing.
        if let Some(name) = w
            .smash
            .as_ref()
            .and_then(crate::expertise::DormantName::of_smash)
            .filter(|n| !n.shipped())
        {
            self.key("smash", |c| c.fail(name.message()));
        }
        for (name, key) in crate::expertise::DormantName::of_weapon(w) {
            if !name.shipped() {
                self.key(key, |c| c.fail(name.message()));
            }
        }
        if self.sim_version < 2 {
            for key in w.named_fields() {
                self.key(key, |c| c.fail("needs sim_version 2"));
            }
        }
    }

    /// The weapon's combo tree: at most `MAX_COMBO_STEPS` steps in all, none deeper
    /// than `MAX_COMBO_DEPTH`, each attack and charge checked, and its smash effect.
    pub(super) fn weapon(&mut self, w: &Weapon) {
        let mut steps = 0;
        self.key("combo", |c| c.branches(&w.combo, 1, &mut steps));
        self.key("dash", |c| c.branches(&w.dash, 1, &mut steps));
        if steps > MAX_COMBO_STEPS {
            self.key("combo", |c| {
                c.fail(format!(
                    "at most {MAX_COMBO_STEPS} steps in a weapon's combos"
                ))
            });
        }
        self.within(
            "window_ticks",
            i64::from(w.window_ticks),
            0,
            i64::from(MAX_COMBO_WINDOW_TICKS),
        );
        self.within(
            "dash_strike_ticks",
            i64::from(w.dash_strike_ticks),
            0,
            i64::from(MAX_DASH_STRIKE_TICKS),
        );
        self.within(
            "assist_range",
            i64::from(w.assist_range.0),
            0,
            i64::from(MAX_ASSIST_RANGE),
        );
        if let Some(effect) = &w.smash {
            self.key("smash", |c| c.smash(effect));
        }
        if let Some(s) = &w.size_stacks {
            self.key("size_stacks", |c| c.size_stacks(s));
        }
        if let Some(songs) = &w.songs {
            self.key("songs", |c| c.songs(songs, &w.combo));
        }
        if let Some(r) = &w.ride {
            self.key("ride", |c| c.ride(r));
        }
        if let Some(e) = &w.element_cycle {
            self.key("element_cycle", |c| c.element_cycle(e));
        }
        if let Some(f) = &w.press_factor {
            self.key("press_factor", |c| {
                c.within(
                    "pct_per_press",
                    i64::from(f.pct_per_press),
                    1,
                    i64::from(crate::limits::MAX_PCT),
                )
            });
        }
    }

    /// A range that reads "lo to hi (found v)" at the current path's `key`.
    fn range(&mut self, key: &'static str, value: u32, lo: u32, hi: u32) {
        if value < lo || value > hi {
            self.key(key, |c| c.fail(format!("{lo} to {hi} (found {value})")));
        }
    }

    /// The songs: the reach, at least one song, and for each song its path (one smash path of the
    /// weapon's combo no other song takes), ticks and percent.
    fn songs(&mut self, s: &crate::weapon::Songs, combo: &Branches) {
        use crate::weapon::{MAX_SONG_REACH_PX, MAX_SONG_REGEN_PCT};
        let song_ticks = u32::from(crate::limits::MAX_SONG_TICKS);
        self.range("reach_px", s.reach_px, 0, MAX_SONG_REACH_PX);
        if s.attack.is_none() && s.speed.is_none() && s.regen.is_none() {
            self.fail("names at least one song");
        }
        let mut taken: Vec<&crate::expertise::StepRef> = Vec::new();
        let named: [(&'static str, Option<SongRow<'_>>); 3] = [
            (
                "attack",
                s.attack
                    .as_ref()
                    .map(|a| (&a.step, a.ticks, a.pct, crate::limits::MAX_PCT)),
            ),
            (
                "speed",
                s.speed.as_ref().map(|a| {
                    (
                        &a.step,
                        a.ticks,
                        a.pct,
                        crate::run_stats::MAX_ATTACK_SPEED_PCT,
                    )
                }),
            ),
            (
                "regen",
                s.regen
                    .as_ref()
                    .map(|a| (&a.step, a.ticks, a.pct, MAX_SONG_REGEN_PCT)),
            ),
        ];
        for (name, song) in named {
            let Some((step, ticks, pct, most)) = song else {
                continue;
            };
            self.key(name, |c| {
                c.key("step", |c| c.song_step(step, combo, &taken));
                c.range("ticks", ticks, 1, song_ticks);
                c.range("pct", pct, 1, most);
            });
            taken.push(step);
        }
    }

    /// The element cycle: 1 to `MAX_CYCLE_LEN` entries, each an element, none twice.
    fn element_cycle(&mut self, e: &crate::weapon::ElementCycle) {
        use crate::weapon::MAX_CYCLE_ELEMENTS;
        if e.elements.is_empty() || e.elements.len() > MAX_CYCLE_ELEMENTS {
            self.key("elements", |c| {
                c.fail(format!(
                    "1 to {MAX_CYCLE_ELEMENTS} elements (found {})",
                    e.elements.len()
                ))
            });
        }
        for (i, element) in e.elements.iter().enumerate() {
            if element.is_physical() {
                self.key("elements", |c| {
                    c.idx(i, |c| c.fail("an element, not an attack type"))
                });
            } else if e.elements[..i].contains(element) {
                self.key("elements", |c| {
                    c.idx(i, |c| c.fail("the cycle already names this element"))
                });
            }
        }
    }

    /// The ride: the length and speed, the ram (its rate within the ride's own length) and the
    /// ends, each once.
    fn ride(&mut self, r: &crate::weapon::Ride) {
        use crate::weapon::{MAX_RIDE_SPEED_PCT, RIDE_END_KINDS, RideEnd};
        let most = u32::from(crate::limits::MAX_RIDE_TICKS);
        self.range("ticks", r.ticks, 1, most);
        self.range("speed_pct", r.speed_pct, 1, MAX_RIDE_SPEED_PCT);
        self.key("ram", |c| {
            c.range(
                "radius_px",
                r.ram.radius_px,
                1,
                crate::rewards::MAX_BURST_RADIUS_PX,
            );
            // At least one pulse: the rate is held to the ride's own length when that is in range.
            let rate_most = if (1..=most).contains(&r.ticks) {
                r.ticks
            } else {
                most
            };
            if r.ram.rate_ticks < 1 || r.ram.rate_ticks > rate_most {
                let how = if (1..=most).contains(&r.ticks) {
                    format!("1 to the ride's ticks {rate_most}")
                } else {
                    format!("1 to {rate_most}")
                };
                c.key("rate_ticks", |c| {
                    c.fail(format!("{how} (found {})", r.ram.rate_ticks))
                });
            }
            c.range("damage_pct", r.ram.damage_pct, 1, crate::limits::MAX_PCT);
        });
        let mut seen = [false; RIDE_END_KINDS];
        for (i, end) in r.ends_on.iter().enumerate() {
            let slot = match end {
                RideEnd::Stun => 0,
                RideEnd::Hit => 1,
            };
            if std::mem::replace(&mut seen[slot], true) {
                self.key("ends_on", |c| {
                    c.idx(i, |c| c.fail("the list already names this end"))
                });
            }
        }
    }

    /// A song's path: one path of 1 to `MAX_COMBO_DEPTH` presses ending in a smash, a step of the
    /// combo, not another song's.
    fn song_step(
        &mut self,
        step: &crate::expertise::StepRef,
        combo: &Branches,
        taken: &[&crate::expertise::StepRef],
    ) {
        use crate::event::Press;
        let crate::expertise::StepRef::Path(p) = step else {
            self.fail("a song names one path");
            return;
        };
        if p.is_empty() || p.len() > MAX_COMBO_DEPTH as usize {
            self.fail(format!(
                "1 to {MAX_COMBO_DEPTH} presses (found {})",
                p.len()
            ));
        } else if p.last() != Some(&Press::Smash) {
            self.fail("a song path ends in a smash");
        } else if step.members_in(combo).is_empty() {
            self.fail("no such step in the weapon's combo");
        } else if taken.contains(&step) {
            self.fail("a path plays one song");
        }
    }

    /// The size stacks' numbers, and the widening they reach together within the range term.
    fn size_stacks(&mut self, s: &crate::weapon::SizeStacks) {
        let range = i64::from(crate::rewards::MAX_RANGE_PCT);
        self.within("pct_per_stack", i64::from(s.pct_per_stack), 1, range);
        self.within(
            "max_stacks",
            i64::from(s.max_stacks),
            1,
            i64::from(crate::limits::MAX_SIZE_STACKS),
        );
        self.within(
            "ticks",
            i64::from(s.ticks),
            1,
            i64::from(crate::limits::MAX_SIZE_TICKS),
        );
        let reach = i64::from(s.pct_per_stack).saturating_mul(i64::from(s.max_stacks));
        if reach > range && i64::from(s.pct_per_stack) <= range {
            self.key("pct_per_stack", |c| {
                c.fail(format!("times max_stacks, at most {range} (found {reach})"))
            });
        }
    }

    fn branches(&mut self, b: &Branches, depth: u32, steps: &mut usize) {
        for (key, step) in [("main", &b.main), ("smash", &b.smash)] {
            let Some(step) = step else {
                continue;
            };
            *steps += 1;
            self.key(key, |c| {
                if depth > MAX_COMBO_DEPTH {
                    c.fail(format!("a combo is at most {MAX_COMBO_DEPTH} steps deep"));
                    return;
                }
                c.key("attack", |c| c.attack_ref(&step.attack));
                if let Some(charge) = &step.charge {
                    c.key("charge", |c| c.charge(charge));
                }
                if let Some(hold) = &step.hold {
                    if step.charge.is_some() {
                        c.key("hold", |c| {
                            c.fail("a step has a charge or a hold, never both")
                        });
                    }
                    c.key("hold", |c| c.hold(hold));
                    // A preset's phases are the content's: `presets::hold_problems` checks them
                    // where the content is known (CS1b-1).
                    if matches!(&step.attack, AttackRef::Inline(p) if !presets::holds_after_active(p))
                    {
                        c.key("attack", |c| {
                            c.fail(
                                "a held step's attack has a recovery with no spawn after its last active phase, where the hold begins",
                            )
                        });
                    }
                }
                c.key("next", |c| c.branches(&step.next, depth + 1, steps));
            });
        }
    }

    /// A held step's hold: the ticks held and the movement are bounded, the
    /// loop's phases are all `active`, and both attacks are checked as any attack's are.
    pub(super) fn hold(&mut self, h: &Hold) {
        self.within(
            "max_ticks",
            i64::from(h.max_ticks),
            1,
            i64::from(MAX_HOLD_TICKS),
        );
        self.within("move_pct", i64::from(h.move_pct), 0, 100);
        self.key("loop", |c| {
            c.attack_ref(&h.loop_attack);
            if matches!(&h.loop_attack, AttackRef::Inline(p) if p.iter().any(|q| q.kind != PhaseKind::Active))
            {
                c.fail("a loop's phases are all active");
            }
        });
        self.key("release", |c| c.attack_ref(&h.release));
    }

    pub(super) fn smash(&mut self, effect: &SmashEffect) {
        match *effect {
            SmashEffect::Pull { distance, ticks } | SmashEffect::Knockback { distance, ticks } => {
                self.within(
                    "distance",
                    i64::from(distance.0),
                    0,
                    i64::from(MAX_PULL_DISTANCE),
                );
                self.within("ticks", i64::from(ticks), 1, i64::from(MAX_PULL_TICKS));
            }
            // No numbers of its own: the rune's come from the runes file, bounded there.
            SmashEffect::Bleed {} => {}
            SmashEffect::Stun { ticks } => {
                self.within("ticks", i64::from(ticks), 1, i64::from(MAX_STUN_TICKS));
            }
            SmashEffect::Harvest {} => {
                if self.sim_version < 2 {
                    self.fail("harvest needs sim_version 2");
                }
            }
            SmashEffect::ApplyRow { ref row, stacks } => {
                if self.sim_version < 2 {
                    self.fail("apply_row needs sim_version 2");
                }
                if !registry::is_well_formed(row.as_str()) {
                    self.key("row", |c| c.fail("not a valid ID (lowercase snake_case)"));
                }
                self.within(
                    "stacks",
                    i64::from(stacks),
                    1,
                    i64::from(crate::statuses::MAX_ROW_STACK_CAP),
                );
            }
            SmashEffect::Reap { stacks, boss_pct } => {
                if self.sim_version < 2 {
                    self.fail("reap needs sim_version 2");
                }
                self.within("stacks", i64::from(stacks), 1, i64::from(MAX_REAP_STACKS));
                self.within(
                    "boss_pct",
                    i64::from(boss_pct),
                    0,
                    i64::from(MAX_REAP_BOSS_PCT),
                );
            }
        }
    }

    /// A charged step. Level 0 is the step's own attack; the levels here are 1 and
    /// up, after 0, rising strictly and all before `max_ticks`; a perfect window ends by the next
    /// level (or `max_ticks`).
    pub(super) fn charge(&mut self, c: &Charge) {
        self.within(
            "max_ticks",
            i64::from(c.max_ticks),
            1,
            i64::from(MAX_CHARGE_TICKS),
        );
        self.within("move_pct", i64::from(c.move_pct), 0, 100);
        if c.levels.is_empty() {
            self.key("levels", |c| c.fail("a charge has at least one level"));
            return;
        }
        if !self.at_most("levels", c.levels.len(), MAX_CHARGE_LEVELS, "levels") {
            return;
        }
        self.key("levels", |ctx| {
            for (i, l) in c.levels.iter().enumerate() {
                let next = c.levels.get(i + 1).map_or(c.max_ticks, |n| n.at_ticks);
                ctx.idx(i, |ctx| {
                    if i == 0 && l.at_ticks == 0 {
                        ctx.key("at_ticks", |c| {
                            c.fail("level 1 comes after 0 (level 0 is the step's own attack)")
                        });
                    }
                    if i > 0 && l.at_ticks <= c.levels[i - 1].at_ticks {
                        ctx.key("at_ticks", |c| c.fail("levels rise strictly"));
                    }
                    if l.at_ticks >= c.max_ticks {
                        ctx.key("at_ticks", |c| c.fail("a level comes before max_ticks"));
                    }
                    if u64::from(l.at_ticks) + u64::from(l.perfect_ticks) > u64::from(next) {
                        ctx.key("perfect_ticks", |c| {
                            c.fail("a perfect window ends by the next level, or max_ticks")
                        });
                    }
                    ctx.within(
                        "perfect_pct",
                        i64::from(l.perfect_pct),
                        0,
                        i64::from(MAX_PERFECT_PCT),
                    );
                    ctx.key("attack", |c| c.attack_ref(&l.attack));
                    if let Some(a) = &l.perfect_attack {
                        ctx.key("perfect_attack", |c| c.attack_ref(a));
                    }
                });
            }
        });
    }

    pub(super) fn evade(&mut self, e: &Evade) {
        self.within(
            "distance",
            i64::from(e.distance.0),
            0,
            i64::from(MAX_EVADE_DISTANCE),
        );
        self.within("ticks", i64::from(e.ticks), 1, i64::from(MAX_EVADE_TICKS));
        self.within(
            "invulnerable_ticks",
            i64::from(e.invulnerable_ticks),
            0,
            i64::from(MAX_EVADE_TICKS),
        );
        self.ticks("cooldown_ticks", e.cooldown_ticks, 0);
        let most = i64::from(MAX_EVADE_CHARGES);
        self.within("charges", i64::from(e.charges), 1, most);
        if let Some(max) = e.max_charges {
            self.within(
                "max_charges",
                i64::from(max),
                i64::from(e.charges).max(1),
                most,
            );
        }
    }

    pub(super) fn charges(&mut self, charges: Option<u16>) {
        if let Some(n) = charges {
            self.within("charges", i64::from(n), 1, i64::from(u16::MAX));
        }
    }
}
