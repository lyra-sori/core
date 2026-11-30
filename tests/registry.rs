//! The registry's own rules (ADR-CONT-2): well-formed IDs, no duplicates, a stable order.

use stella_rain_core::registry::{ENTRIES, Kind, find, is_well_formed};
use stella_rain_core::version::SIM_VERSION;

#[test]
fn every_id_is_well_formed() {
    for e in ENTRIES {
        assert!(is_well_formed(e.id), "{}", e.id);
    }
}

#[test]
fn entries_are_sorted_by_kind_then_id_without_duplicates() {
    let order = |k: Kind| match k {
        Kind::Asset => 0,
        Kind::Palette => 1,
        Kind::Orb => 2,
        Kind::Preset => 3,
        Kind::Status => 4,
        Kind::Weapon => 5,
        Kind::Mode => 6,
        Kind::Upgrade => 7,
    };
    for pair in ENTRIES.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        assert!(
            (order(a.kind), a.id) < (order(b.kind), b.id),
            "{} before {}",
            a.id,
            b.id
        );
    }
}

#[test]
fn only_presets_take_arguments_and_nothing_is_from_the_future() {
    for e in ENTRIES {
        // `cmp`, not `<=`: while the version is 0 clippy calls the comparison absurd.
        assert!(e.introduced.cmp(&SIM_VERSION).is_le(), "{}", e.id);
        assert!(e.kind == Kind::Preset || e.args == 0, "{}", e.id);
    }
}

#[test]
fn find_matches_the_kind() {
    assert!(find(ENTRIES, Kind::Asset, "bat").is_some());
    assert!(find(ENTRIES, Kind::Palette, "bat").is_none());
    assert!(find(ENTRIES, Kind::Preset, "aimed_single").is_some_and(|e| e.args == 1));
}

#[test]
fn id_format_rules() {
    for ok in ["a", "bat", "horns_2", "a_b_c", &"a".repeat(32)] {
        assert!(is_well_formed(ok), "{ok}");
    }
    for bad in [
        "",
        "A",
        "2bat",
        "_bat",
        "bat-2",
        "bat 2",
        "é",
        &"a".repeat(33),
    ] {
        assert!(!is_well_formed(bad), "{bad}");
    }
}

#[test]
fn the_combo_upgrades_are_registered_in_version_1() {
    // ADR-CONT-2: the permanent upgrades that open the AAB and AAAB steps.
    for id in [
        "giant_hammer_aaab",
        "giant_hammer_aab",
        "giant_sword_aaab",
        "giant_sword_aab",
    ] {
        let e = find(ENTRIES, Kind::Upgrade, id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(e.introduced, 1, "{id}");
    }
    assert!(find(ENTRIES, Kind::Weapon, "giant_sword_aab").is_none());
}

#[test]
fn the_upgrade_list_has_room_for_every_upgrade() {
    let n = ENTRIES.iter().filter(|e| e.kind == Kind::Upgrade).count();
    assert!(n <= stella_rain_core::registry::MAX_UPGRADES);
}

#[test]
fn every_registry_id_is_introduced_in_version_1_but_the_yo_yo_the_umbrella_the_tuna_the_scissors_the_scythe_and_the_recorder()
 {
    // Version 1 is the first version, so every ID is introduced in it, except the Yo-Yo, the
    // Umbrella, the Tuna, the Scissors, the Scythe and the Recorder, which `sim_version` 2 brought (a pack of version 1 holds no entry for
    // them).
    assert!(!ENTRIES.is_empty());
    for e in ENTRIES {
        let want = if matches!(
            e.id,
            "giant_yo_yo"
                | "giant_umbrella"
                | "giant_tuna"
                | "giant_scissors"
                | "giant_scythe"
                | "giant_recorder"
        ) {
            2
        } else {
            1
        };
        assert_eq!(e.introduced, want, "{}", e.id);
    }
}

#[test]
fn preset_arguments_have_valid_bounds() {
    use stella_rain_core::validate::limits::{MAX_NUMBER, MAX_ZONE_TICKS};

    for e in ENTRIES {
        assert_eq!(
            e.arg_bounds.len(),
            usize::from(e.args),
            "entry {} arg_bounds len must match args",
            e.id
        );
        if e.kind != Kind::Preset || e.args == 0 {
            assert!(
                e.arg_bounds.is_empty(),
                "non-preset or arity-0 entry {} must have empty arg_bounds",
                e.id
            );
        }

        let mut names = std::collections::BTreeSet::new();
        for b in e.arg_bounds {
            assert!(
                b.min <= b.max,
                "entry {} arg {} min {} > max {}",
                e.id,
                b.name,
                b.min,
                b.max
            );
            assert!(
                b.min >= -MAX_NUMBER && b.max <= MAX_NUMBER,
                "entry {} arg {} bounds [{}, {}] outside +-MAX_NUMBER",
                e.id,
                b.name,
                b.min,
                b.max
            );
            assert!(
                is_well_formed(b.name),
                "entry {} arg {} name must be well-formed lowercase snake_case",
                e.id,
                b.name
            );
            assert!(
                names.insert(b.name),
                "entry {} duplicate argument name {}",
                e.id,
                b.name
            );
        }
    }

    assert_eq!(MAX_ZONE_TICKS, 600);
    assert_eq!(
        stella_rain_core::registry::MAX_WIND_UP,
        i32::try_from(MAX_ZONE_TICKS).unwrap()
    );
    for id in ["aimed_single", "aimed_spread", "spiral"] {
        let e = find(ENTRIES, Kind::Preset, id).unwrap_or_else(|| panic!("{id}"));
        assert_eq!(e.arg_bounds.len(), 1, "{id}");
        assert_eq!(e.arg_bounds[0].name, "wind_up_ticks", "{id}");
        assert_eq!(e.arg_bounds[0].min, 0, "{id}");
        assert_eq!(e.arg_bounds[0].max, 600, "{id}");
    }
}

/// The statuses a stage skill can name are three of the table's eight built-in rows: the
/// damage-over-time statuses and the stun are applied by runes, weapons and rules, so
/// registering one would let a stage pass validation and apply nothing.
#[test]
fn only_the_statuses_a_skill_can_apply_are_registered() {
    use stella_rain_core::statuses::{BUILTIN_IDS, Statuses};
    let registered: Vec<&str> = ENTRIES
        .iter()
        .filter(|e| e.kind == Kind::Status)
        .map(|e| e.id)
        .collect();
    assert_eq!(registered, ["atk_up", "slow", "vulnerable"]);
    let rows = Statuses::bundled().rows();
    for id in &registered {
        let at = BUILTIN_IDS
            .iter()
            .position(|b| b == id)
            .expect("a built-in");
        assert_eq!(rows[at].id.as_str(), *id, "{id} sits at its built-in row");
    }
    for id in ["bleed", "poison", "burn", "stun", "repeat_bleed"] {
        assert!(find(ENTRIES, Kind::Status, id).is_none(), "{id}");
    }
}

#[test]
fn a_stage_skill_naming_the_stun_is_refused_at_its_status() {
    use stella_rain_core::stage_skill::StageSkills;
    use stella_rain_core::validate::Error;
    use stella_rain_core::version::Versions;
    let skill = |status: &str| {
        serde_json::json!({ "stage_skills": [{
            "id": "test_skill", "icon": "icon_nova", "ahead": 25600,
            "levels": [{ "cooldown_ticks": 120, "effects": [{
                "type": "area_status", "status": status, "radius": 64, "value_pct": 25,
                "duration_ticks": 60 }] }] }] })
    };
    let parse =
        |v: &serde_json::Value| StageSkills::parse(v.to_string().as_bytes(), Versions::CURRENT);
    parse(&skill("slow")).expect("a registered status is accepted");
    let Err(Error::Invalid(issues)) = parse(&skill("stun")) else {
        panic!("the stun is not a stage skill's status");
    };
    assert!(
        issues.iter().any(|i| i.path.ends_with(".status")),
        "{issues:?}"
    );
}
