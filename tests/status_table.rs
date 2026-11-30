//! The pack's `statuses.json`: the table of status rows (the eight built-ins first) and the
//! reactions between elements. The file is strict, bounded and read at `sim_version` 2 only.

use serde_json::{Value, json};
use stella_rain_core::statuses::{BUILTIN_IDS, MAX_STATUSES_BYTES, Statuses};
use stella_rain_core::validate::Error;
use stella_rain_core::version::Versions;

/// The eight built-in rows and no reaction: today's ceilings.
fn base() -> Value {
    let rows: Vec<Value> = BUILTIN_IDS
        .iter()
        .zip([(5, 18000), (5, 18000), (5, 18000), (10, 3600), (10, 3600), (10, 3600), (1, 120), (10, 3600)])
        .map(|(id, (cap, ticks))| {
            json!({"id": id, "targets": ["regular", "elite", "boss"], "stack_cap": cap, "ticks": ticks})
        })
        .collect();
    json!({"rows": rows, "reactions": []})
}

fn parse_at(v: &Value, versions: Versions) -> Result<Statuses, Error> {
    Statuses::parse(v.to_string().as_bytes(), versions)
}

fn parse(v: &Value) -> Result<Statuses, Error> {
    parse_at(v, Versions::CURRENT)
}

fn issues(v: &Value) -> Vec<(String, String)> {
    match parse(v) {
        Err(Error::Invalid(i)) => i.into_iter().map(|i| (i.path, i.message)).collect(),
        Err(other) => panic!("expected Invalid, got {other:?}"),
        Ok(_) => panic!("expected Err, got Ok for {v}"),
    }
}

/// The file is refused at `path`, and the message names `bound`.
#[track_caller]
fn refused(v: &Value, path: &str, bound: &str) {
    let found = match parse(v) {
        Ok(_) => panic!("expected Err, got Ok for {path} ({bound}): {v}"),
        Err(Error::Invalid(i)) => i,
        Err(other) => panic!("expected Invalid at {path}, got {other:?}"),
    };
    assert!(
        found
            .iter()
            .any(|i| i.path == path && i.message.contains(bound)),
        "{path} naming {bound:?} not among {:?}",
        found
            .iter()
            .map(|i| (&i.path, &i.message))
            .collect::<Vec<_>>()
    );
}

#[track_caller]
fn accepted(v: &Value) -> Statuses {
    parse(v).unwrap_or_else(|e| panic!("expected Ok, got {e:?} for {v}"))
}

fn row(id: &str) -> Value {
    json!({"id": id, "targets": ["regular"], "stack_cap": 3, "ticks": 300})
}

/// The base with one content row added.
fn with_row(extra: Value) -> Value {
    let mut v = base();
    v["rows"].as_array_mut().unwrap().push(extra);
    v
}

// ---- A. The file and the rows ----

#[test]
fn the_eight_built_in_rows_parse() {
    let s = accepted(&base());
    let rows: Vec<(u8, u32)> = s
        .builtin_rows()
        .iter()
        .map(|r| (r.stack_cap, r.ticks))
        .collect();
    assert_eq!(
        rows,
        [
            (5, 18000),
            (5, 18000),
            (5, 18000),
            (10, 3600),
            (10, 3600),
            (10, 3600),
            (1, 120),
            (10, 3600)
        ]
    );
    assert_eq!(s.rows().len(), 8);
    assert!(s.reactions().is_empty());
}

#[test]
fn a_file_over_the_limit_is_refused_before_the_parse() {
    let mut bytes = base().to_string().into_bytes();
    bytes.resize(MAX_STATUSES_BYTES + 1, b' ');
    assert_eq!(
        Statuses::parse(&bytes, Versions::CURRENT),
        Err(Error::TooLarge {
            size: MAX_STATUSES_BYTES + 1,
            limit: 32768
        })
    );
}

#[test]
fn an_unknown_key_is_a_parse_error() {
    let mut cases = Vec::new();
    let mut v = base();
    v["extra"] = json!(1);
    cases.push(v);
    let mut v = base();
    v["rows"][0]["extra"] = json!(1);
    cases.push(v);
    let mut v = with_row(row("mark"));
    v["rows"][8]["on_death"] = json!({"burst": {"radius": 8, "damage_pct": 10}, "extra": 1});
    cases.push(v);
    let mut v = base();
    v["reactions"] = json!([{"id": "vaporize", "held": "pyro", "hit": "hydro",
        "effects": [{"type": "knockback", "distance": 8, "extra": 1}]}]);
    cases.push(v);
    for v in cases {
        assert!(matches!(parse(&v), Err(Error::Parse { .. })), "{v}");
    }
}

#[test]
fn the_versions_are_checked() {
    let at = |schema_version, sim_version| Versions {
        schema_version,
        sim_version,
    };
    let cur = Versions::CURRENT;
    assert!(parse_at(&base(), at(cur.schema_version, 2)).is_ok());
    match parse_at(&base(), at(cur.schema_version, 1)) {
        Err(Error::Invalid(i)) => {
            assert!(
                i.iter()
                    .any(|i| i.path == "$" && i.message == "needs sim_version 2")
            );
        }
        other => panic!("expected Invalid, got {other:?}"),
    }
    for bad in [at(0, 2), at(cur.schema_version + 1, 2)] {
        assert!(
            matches!(
                parse_at(&base(), bad),
                Err(Error::UnsupportedVersion { .. })
            ),
            "{bad:?}"
        );
    }
    for sim in [0, 3] {
        assert!(
            parse_at(&base(), at(cur.schema_version, sim)).is_err(),
            "sim {sim}"
        );
    }
}

#[test]
fn the_row_count_and_order_are_held() {
    let mut v = base();
    v["rows"].as_array_mut().unwrap().pop();
    refused(&v, "$.rows", "8");
    let mut v = base();
    for i in 0..9 {
        v["rows"]
            .as_array_mut()
            .unwrap()
            .push(row(&format!("extra_{i}")));
    }
    refused(&v, "$.rows", "16");
    let mut v = base();
    v["rows"].as_array_mut().unwrap().swap(0, 1);
    refused(&v, "$.rows[0].id", "atk_up");
    let mut v = base();
    v["rows"][3]["id"] = json!("scorch");
    refused(&v, "$.rows[3].id", "bleed");
    let mut v = with_row(row("mark"));
    v["rows"][8]["id"] = json!("slow");
    refused(&v, "$.rows[8].id", "unique");
    for bad in ["Mark", "a23456789012345678901234567890123"] {
        let mut v = with_row(row(bad));
        v["rows"][8]["id"] = json!(bad);
        refused(&v, "$.rows[8].id", "snake_case");
    }
    accepted(&with_row(row("mark")));
}

#[test]
fn targets_stack_cap_and_ticks_are_bounded() {
    for i in [0, 8] {
        let base = if i == 8 {
            with_row(row("mark"))
        } else {
            base()
        };
        let at = |field: &str, value: Value| {
            let mut v = base.clone();
            v["rows"][i][field] = value;
            v
        };
        refused(
            &at("targets", json!([])),
            &format!("$.rows[{i}].targets"),
            "at least one",
        );
        refused(
            &at("targets", json!(["boss", "boss"])),
            &format!("$.rows[{i}].targets"),
            "repeat",
        );
        for cap in [0, 11] {
            refused(
                &at("stack_cap", json!(cap)),
                &format!("$.rows[{i}].stack_cap"),
                "1 to 10",
            );
        }
        for ticks in [0, 18001] {
            refused(
                &at("ticks", json!(ticks)),
                &format!("$.rows[{i}].ticks"),
                "1 to 18000",
            );
        }
        accepted(&at("stack_cap", json!(1)));
        accepted(&at("stack_cap", json!(10)));
        accepted(&at("ticks", json!(1)));
        accepted(&at("ticks", json!(18000)));
    }
    let mut v = base();
    v["rows"][6]["stack_cap"] = json!(2);
    refused(&v, "$.rows[6].stack_cap", "never stacks");
}

#[test]
fn a_built_in_row_holds_no_hook() {
    let hooks = [
        (
            "on_death",
            json!({"burst": {"radius": 8, "damage_pct": 10}}),
        ),
        (
            "detonate",
            json!({"by": "smash_hit", "pct_per_stack": 10, "boss_pct": 5}),
        ),
        (
            "pulse",
            json!({"every_ticks": 60, "damage_pct": 5, "targets": ["regular"]}),
        ),
        ("vulnerable_pct", json!(20)),
        ("control", json!({"type": "sleep"})),
        (
            "aura",
            json!({"elements": ["pyro"], "apply_cooldowns": {"normals": 1, "smashes": 1, "area": 1}}),
        ),
    ];
    for (name, value) in hooks {
        let mut v = base();
        v["rows"][2][name] = value;
        refused(&v, &format!("$.rows[2].{name}"), "code");
    }
}

// ---- B. Content rows ----

fn content_rows() -> Value {
    let mut mark = row("mark");
    mark["targets"] = json!(["regular", "elite", "boss"]);
    mark["detonate"] =
        json!({"by": "smash_hit", "pct_per_stack": 50, "boss_pct": 25, "radius": 48});
    mark["on_death"] = json!({"spread": {"count": 2, "radius": 64, "stacks": "carry"}});
    let mut infection = row("infection");
    infection["on_death"] = json!({
        "burst": {"radius": 40, "damage_pct": 100, "damage_type": "dendro"},
        "spread": {"count": 3, "radius": 64, "stacks": 1}});
    infection["vulnerable_pct"] = json!(20);
    infection["pulse"] = json!({"every_ticks": 60, "damage_pct": 10, "targets": ["regular"]});
    let mut sleep = row("sleep");
    sleep["control"] = json!({"type": "sleep", "breaks_on_hit": true});
    let mut aura = row("aura");
    aura["aura"] = json!({
        "elements": ["pyro", "hydro", "electro", "cryo", "dendro"],
        "apply_cooldowns": {"normals": 60, "smashes": 60, "area": 30}});
    let mut v = base();
    v["rows"]
        .as_array_mut()
        .unwrap()
        .extend([mark, infection, sleep, aura]);
    v
}

#[test]
fn the_design_s_content_rows_are_accepted_together() {
    let s = accepted(&content_rows());
    assert_eq!(s.rows().len(), 12);
    // The shapes round-trip: absent keys stay absent.
    let back = serde_json::to_value(&s.rows()[10]).unwrap();
    assert_eq!(
        back["control"],
        json!({"type": "sleep", "breaks_on_hit": true})
    );
}

/// `content_rows()` with `edit` applied to row `i`.
fn edited(i: usize, edit: impl FnOnce(&mut Value)) -> Value {
    let mut v = content_rows();
    edit(&mut v["rows"][i]);
    v
}

#[test]
fn on_death_is_bounded() {
    refused(
        &edited(9, |r| r["on_death"] = json!({})),
        "$.rows[9].on_death",
        "burst or spread",
    );
    for radius in [0, 129] {
        refused(
            &edited(9, |r| r["on_death"]["burst"]["radius"] = json!(radius)),
            "$.rows[9].on_death.burst.radius",
            "1 to 128",
        );
    }
    for pct in [0, 1001] {
        refused(
            &edited(9, |r| r["on_death"]["burst"]["damage_pct"] = json!(pct)),
            "$.rows[9].on_death.burst.damage_pct",
            "1 to 1000",
        );
    }
    for count in [0, 5] {
        refused(
            &edited(9, |r| r["on_death"]["spread"]["count"] = json!(count)),
            "$.rows[9].on_death.spread.count",
            "1 to 4",
        );
    }
    for radius in [0, 129] {
        refused(
            &edited(9, |r| r["on_death"]["spread"]["radius"] = json!(radius)),
            "$.rows[9].on_death.spread.radius",
            "1 to 128",
        );
    }
    for stacks in [0, 11] {
        refused(
            &edited(9, |r| r["on_death"]["spread"]["stacks"] = json!(stacks)),
            "$.rows[9].on_death.spread.stacks",
            "1 to 10",
        );
    }
}

#[test]
fn detonate_and_pulse_are_bounded() {
    for (field, bad) in [
        ("pct_per_stack", 0),
        ("pct_per_stack", 1001),
        ("boss_pct", 0),
        ("boss_pct", 1001),
    ] {
        refused(
            &edited(8, |r| r["detonate"][field] = json!(bad)),
            &format!("$.rows[8].detonate.{field}"),
            "1 to 1000",
        );
    }
    refused(
        &edited(8, |r| r["detonate"]["radius"] = json!(129)),
        "$.rows[8].detonate.radius",
        "0 to 128",
    );
    let mut v = content_rows();
    v["rows"][8]["detonate"]["by"] = json!("normal_hit");
    assert!(matches!(parse(&v), Err(Error::Parse { .. })));
    for t in [0, 18001] {
        refused(
            &edited(9, |r| r["pulse"]["every_ticks"] = json!(t)),
            "$.rows[9].pulse.every_ticks",
            "1 to 18000",
        );
    }
    refused(
        &edited(9, |r| r["pulse"]["damage_pct"] = json!(0)),
        "$.rows[9].pulse.damage_pct",
        "1 to 1000",
    );
    refused(
        &edited(9, |r| r["pulse"]["targets"] = json!([])),
        "$.rows[9].pulse.targets",
        "at least one",
    );
    refused(
        &edited(9, |r| r["pulse"]["targets"] = json!(["boss"])),
        "$.rows[9].pulse.targets",
        "subset",
    );
}

#[test]
fn vulnerable_control_and_aura_are_bounded() {
    for pct in [0, 1001] {
        refused(
            &edited(9, |r| r["vulnerable_pct"] = json!(pct)),
            "$.rows[9].vulnerable_pct",
            "1 to 1000",
        );
    }
    refused(
        &edited(10, |r| r["targets"] = json!(["regular", "elite"])),
        "$.rows[10].control",
        "regular",
    );
    let mut v = content_rows();
    let mut second = row("aura_two");
    second["aura"] = v["rows"][11]["aura"].clone();
    v["rows"].as_array_mut().unwrap().push(second);
    refused(&v, "$.rows[12].aura", "one aura");
    refused(
        &edited(11, |r| r["aura"]["elements"] = json!([])),
        "$.rows[11].aura.elements",
        "at least one",
    );
    refused(
        &edited(11, |r| r["aura"]["elements"] = json!(["pyro", "pyro"])),
        "$.rows[11].aura.elements",
        "repeat",
    );
    refused(
        &edited(11, |r| r["aura"]["elements"] = json!(["slash"])),
        "$.rows[11].aura.elements",
        "element",
    );
    for c in [0, 256] {
        for field in ["normals", "smashes", "area"] {
            refused(
                &edited(11, |r| r["aura"]["apply_cooldowns"][field] = json!(c)),
                &format!("$.rows[11].aura.apply_cooldowns.{field}"),
                "1 to 255",
            );
        }
    }
}

// ---- C. Reactions ----

fn reaction(id: &str, held: &str, hit: &str, effects: Value) -> Value {
    json!({"id": id, "held": held, "hit": hit, "effects": effects})
}

/// The base plus a content `sleep` row and the given reactions.
fn with_reactions(reactions: Vec<Value>) -> Value {
    let mut v = with_row({
        let mut s = row("sleep");
        s["control"] = json!({"type": "sleep"});
        s
    });
    v["reactions"] = Value::Array(reactions);
    v
}

const ELEMENTS: [&str; 7] = ["pyro", "hydro", "electro", "cryo", "anemo", "geo", "dendro"];

#[test]
fn the_design_s_pairs_are_accepted() {
    let burst = json!([{"type": "burst", "radius": 48, "damage_pct": 150}]);
    let mut keeper = reaction("dendro_cryo", "cryo", "dendro", json!([]));
    keeper["keeps_held"] = json!(true);
    let mut either = reaction(
        "overload",
        "pyro",
        "electro",
        json!([
        {"type": "burst", "radius": 48, "damage_pct": 150}, {"type": "knockback", "distance": 32}]),
    );
    either["either_order"] = json!(true);
    let v = with_reactions(vec![
        reaction("vaporize", "hydro", "pyro", burst.clone()),
        reaction(
            "electro_charged",
            "hydro",
            "electro",
            json!([{"type": "status", "which": "vulnerable", "ticks": 180, "value_pct": 30}]),
        ),
        reaction(
            "freeze",
            "hydro",
            "cryo",
            json!([{"type": "status", "which": "sleep", "ticks": 120}]),
        ),
        either,
        keeper,
    ]);
    let s = accepted(&v);
    assert_eq!(s.reactions().len(), 5);
    // `keeps_held: false` is written back without the key.
    assert!(
        serde_json::to_value(&s.reactions()[0])
            .unwrap()
            .get("keeps_held")
            .is_none()
    );
}

#[test]
fn the_pair_count_is_held() {
    let rows: Vec<Value> = (0..43)
        .map(|i| {
            reaction(
                &format!("r{i}"),
                "pyro",
                "hydro",
                json!([{"type": "knockback", "distance": 8}]),
            )
        })
        .collect();
    refused(&with_reactions(rows), "$.reactions", "42");
    let mut pairs = Vec::new();
    for (i, a) in ELEMENTS.iter().enumerate() {
        for b in &ELEMENTS[i + 1..] {
            let mut r = reaction(
                &format!("{a}_{b}"),
                a,
                b,
                json!([{"type": "knockback", "distance": 8}]),
            );
            r["either_order"] = json!(true);
            pairs.push(r);
        }
    }
    assert_eq!(pairs.len(), 21);
    accepted(&with_reactions(pairs.clone()));
    pairs.push(reaction(
        "one_more",
        "pyro",
        "hydro",
        json!([{"type": "knockback", "distance": 8}]),
    ));
    refused(&with_reactions(pairs), "$.reactions", "42");
}

#[test]
fn a_pair_is_held_once() {
    let k = json!([{"type": "knockback", "distance": 8}]);
    let dup = vec![
        reaction("a", "pyro", "hydro", k.clone()),
        reaction("b", "pyro", "hydro", k.clone()),
    ];
    refused(&with_reactions(dup), "$.reactions[1]", "pair");
    let mut either = reaction("a", "pyro", "hydro", k.clone());
    either["either_order"] = json!(true);
    refused(
        &with_reactions(vec![either, reaction("b", "hydro", "pyro", k.clone())]),
        "$.reactions[1]",
        "pair",
    );
    accepted(&with_reactions(vec![
        reaction("a", "pyro", "hydro", k.clone()),
        reaction("b", "hydro", "pyro", k.clone()),
    ]));
    // An element outside the aura's is dormant, not refused.
    accepted(&with_reactions(vec![reaction(
        "a",
        "geo",
        "anemo",
        k.clone(),
    )]));
    refused(
        &with_reactions(vec![reaction("a", "pyro", "pyro", k.clone())]),
        "$.reactions[0]",
        "different",
    );
    refused(
        &with_reactions(vec![reaction("a", "slash", "pyro", k.clone())]),
        "$.reactions[0].held",
        "element",
    );
    refused(
        &with_reactions(vec![reaction("a", "pyro", "pierce", k.clone())]),
        "$.reactions[0].hit",
        "element",
    );
    refused(
        &with_reactions(vec![
            reaction("a", "pyro", "hydro", k.clone()),
            reaction("a", "geo", "cryo", k.clone()),
        ]),
        "$.reactions[1].id",
        "unique",
    );
    refused(
        &with_reactions(vec![reaction("Vapor", "pyro", "hydro", k)]),
        "$.reactions[0].id",
        "snake_case",
    );
}

#[test]
fn effects_are_bounded() {
    let k = json!({"type": "knockback", "distance": 8});
    refused(
        &with_reactions(vec![reaction("a", "pyro", "hydro", json!([k, k, k, k]))]),
        "$.reactions[0].effects",
        "3",
    );
    refused(
        &with_reactions(vec![reaction("a", "pyro", "hydro", json!([]))]),
        "$.reactions[0].effects",
        "keeps_held",
    );
    let mut inert = reaction("a", "pyro", "hydro", json!([]));
    inert["keeps_held"] = json!(true);
    accepted(&with_reactions(vec![inert]));
    let one = |effect: Value| with_reactions(vec![reaction("a", "pyro", "hydro", json!([effect]))]);
    let p = "$.reactions[0].effects[0]";
    refused(
        &one(json!({"type": "burst", "radius": 129, "damage_pct": 10})),
        &format!("{p}.radius"),
        "0 to 128",
    );
    for pct in [0, 1001] {
        refused(
            &one(json!({"type": "burst", "radius": 8, "damage_pct": pct})),
            &format!("{p}.damage_pct"),
            "1 to 1000",
        );
    }
    accepted(&one(
        json!({"type": "burst", "radius": 0, "damage_pct": 10}),
    ));
    refused(
        &one(json!({"type": "status", "which": "nothing", "ticks": 9})),
        &format!("{p}.which"),
        "stun, slow, vulnerable or a content row other than the aura row",
    );
    let mut aura = base();
    aura["rows"].as_array_mut().unwrap().push({
        let mut a = row("aura");
        a["aura"] = json!({"elements": ["pyro"], "apply_cooldowns": {"normals": 1, "smashes": 1, "area": 1}});
        a
    });
    aura["reactions"] = json!([reaction(
        "a",
        "pyro",
        "hydro",
        json!([{"type": "status", "which": "aura", "ticks": 9}])
    )]);
    refused(&aura, &format!("{p}.which"), "aura");
    for t in [0, 18001] {
        refused(
            &one(json!({"type": "status", "which": "slow", "ticks": t, "value_pct": 10})),
            &format!("{p}.ticks"),
            "1 to 18000",
        );
    }
    refused(
        &one(json!({"type": "status", "which": "slow", "ticks": 9, "value_pct": 1001})),
        &format!("{p}.value_pct"),
        "1 to 1000",
    );
    for d in [0, 65] {
        refused(
            &one(json!({"type": "knockback", "distance": d})),
            &format!("{p}.distance"),
            "1 to 64",
        );
    }
    let _ = issues;
}

const WHICH: &str = "stun, slow, vulnerable or a content row other than the aura row";

#[test]
fn a_status_effect_names_stun_slow_vulnerable_or_a_content_row() {
    let one = |effect: Value| with_reactions(vec![reaction("a", "pyro", "hydro", json!([effect]))]);
    let p = "$.reactions[0].effects[0]";
    for which in ["bleed", "poison", "burn", "atk_up", "repeat_bleed"] {
        refused(
            &one(json!({"type": "status", "which": which, "ticks": 9})),
            &format!("{p}.which"),
            WHICH,
        );
    }
    accepted(&one(json!({"type": "status", "which": "stun", "ticks": 9})));
    accepted(&one(
        json!({"type": "status", "which": "slow", "ticks": 9, "value_pct": 40}),
    ));
    accepted(&one(
        json!({"type": "status", "which": "vulnerable", "ticks": 9, "value_pct": 25}),
    ));
    accepted(&one(
        json!({"type": "status", "which": "sleep", "ticks": 9}),
    ));
    accepted(&one(
        json!({"type": "status", "which": "sleep", "ticks": 9, "value_pct": 5}),
    ));
}

#[test]
fn slow_and_vulnerable_need_a_value_and_a_stun_has_none() {
    let one = |effect: Value| with_reactions(vec![reaction("a", "pyro", "hydro", json!([effect]))]);
    let p = "$.reactions[0].effects[0].value_pct";
    for which in ["slow", "vulnerable"] {
        refused(
            &one(json!({"type": "status", "which": which, "ticks": 9})),
            p,
            "needs value_pct, 1 to 1000",
        );
    }
    refused(
        &one(json!({"type": "status", "which": "stun", "ticks": 9, "value_pct": 5})),
        p,
        "a stun has no value_pct",
    );
}

// ---- The bundled table and the content hash ----

#[test]
fn the_bundled_table_is_the_file_on_disk_parsed() {
    let bytes = stella_rain_core::pack::ContentFiles::bundled_file("statuses");
    let parsed = Statuses::parse(bytes, Versions::CURRENT).expect("the bundled file loads");
    assert_eq!(Statuses::bundled(), &parsed);
    assert_eq!(Statuses::bundled().rows().len(), 11);
    assert_eq!(Statuses::bundled().rows()[8].id.as_str(), "infection");
    assert!(Statuses::bundled().reactions().is_empty());
}

#[test]
fn the_content_hash_covers_a_table_that_is_not_the_bundled_one() {
    use stella_rain_core::run_content::RunContent;
    use stella_rain_core::run_replay::content_sha256_with;
    let bundled = RunContent::bundled();
    // Replacing the rules file with itself makes the hash derived instead of the pack's.
    let derived = bundled.clone().with_rules(bundled.rules().clone());
    assert_ne!(
        content_sha256_with("trial", &derived),
        content_sha256_with("trial", bundled),
        "a derived hash is not the pack's"
    );
    let same = bundled.clone().with_statuses(Statuses::bundled().clone());
    let hex = |sha: [u8; 32]| sha.iter().map(|b| format!("{b:02x}")).collect::<String>();
    assert_eq!(
        content_sha256_with("trial", &same),
        content_sha256_with("trial", &derived)
    );
    // An absolute pin: content with the bundled table hashes as it did before the engine read
    // the table, so no derived hash a replay pinned moves. Removing the omission in
    // `hash_content` makes this red. It moves with any change to the bundled content, as the
    // pack pins do: re-pin it in the same change.
    assert_eq!(
        hex(content_sha256_with("trial", &derived).unwrap()),
        "4116c1e43872132fff8beed48050fe4893757cb9842b35539cc8a27befb63ba7",
        "the bundled table adds nothing to a derived hash"
    );
    let mut v = base();
    v["rows"][0]["ticks"] = json!(17_000);
    let changed = bundled.clone().with_statuses(accepted(&v));
    assert_ne!(
        content_sha256_with("trial", &changed),
        content_sha256_with("trial", &derived)
    );
}

// ---- Text keys ----

#[test]
fn every_status_row_has_a_text_in_both_languages() {
    use stella_rain_core::pack::Pack;
    use stella_rain_core::text::{TextSet, TextTable};
    let pack = Pack::bundled();
    let keys = TextTable::shown_keys(pack);
    let set = TextSet::bundled();
    for row in pack.content().statuses().rows() {
        let key = format!("statuses/{}", row.id.as_str());
        assert!(keys.contains(&key), "{key} is not a shown key");
        for locale in ["en", "ko"] {
            let entry = set
                .table(locale)
                .and_then(|t| t.get(&key))
                .unwrap_or_else(|| panic!("{locale}: no text for {key}"));
            assert!(
                (1..=32).contains(&entry.title.chars().count()),
                "{locale} {key}"
            );
            assert!(entry.description.chars().count() <= 160, "{locale} {key}");
        }
    }
    assert_eq!(set.check_pack(pack), Ok(()));
}

// ---- At most one detonate row ----

#[test]
fn at_most_one_row_holds_a_detonate_hook() {
    // One holds it: the design's rows load.
    accepted(&content_rows());
    let second = |i: usize| {
        let mut v = content_rows();
        v["rows"][i]["detonate"] = json!({"by": "smash_hit", "pct_per_stack": 10, "boss_pct": 10});
        v
    };
    // The mark row is row 8; a second row naming it is refused at its own path, and only there.
    for j in [9, 10, 11] {
        // infection, sleep, aura
        refused(
            &second(j),
            &format!("$.rows[{j}].detonate"),
            "at most one detonate row",
        );
        let found = issues(&second(j));
        assert!(
            !found.iter().any(|(p, _)| p == "$.rows[8].detonate"),
            "the first holder is not refused: {found:?}"
        );
    }
    // Two extra holders: both are refused.
    let mut v = second(9);
    v["rows"][10]["detonate"] = json!({"by": "smash_hit", "pct_per_stack": 10, "boss_pct": 10});
    let found = issues(&v);
    for j in [9, 10] {
        assert!(
            found
                .iter()
                .any(|(p, m)| *p == format!("$.rows[{j}].detonate")
                    && m.contains("at most one detonate row")),
            "{found:?}"
        );
    }
}
