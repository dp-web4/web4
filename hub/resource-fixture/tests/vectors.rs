//! Stage A vector gates. A1 cooperative assurance; synthetic.
//!
//! Green here in step 1 means: every vector is RED against every deliberately
//! wrong stub, the red log agrees with the Python mirror, the harness's own
//! guards bite their controls, and no hub member depends on this crate.
//! The conformance test against the real engine is `#[ignore]`d until step 2.

use serde_json::Value;
use web4_hub_resource_fixture as fx;

#[test]
fn every_vector_is_red_against_every_stub() {
    let fixtures = fx::load_json("fixtures.json");
    let codes = fx::load_json("refusal_codes.v0.json");
    let vectors = fx::load_vectors();
    assert!(vectors.len() >= 27, "vector set shrank to {}", vectors.len());
    let mut vacuous = Vec::new();
    for v in &vectors {
        for mut s in fx::stubs(&codes) {
            if fx::run_vector(v, s.as_mut(), &fixtures, &codes).is_none() {
                vacuous.push(format!("{} passes {}", v["id"], s.name()));
            }
        }
        // Red only at setup proves nothing about a guard: the yes-to-everything
        // stub must also fail on some step after the first.
        let later = fx::failing_steps(v, &mut fx::HappyPathStub, &fixtures, &codes);
        if !later.iter().any(|&i| i > 0) {
            vacuous.push(format!("{} fails the happy-path stub only at setup", v["id"]));
        }
    }
    assert!(vacuous.is_empty(), "vacuous vectors: {vacuous:#?}");
}

#[test]
fn red_log_agrees_with_python_mirror() {
    let committed = fx::load_json("red_log.json");
    let recomputed = fx::red_log();
    if committed != recomputed {
        let c = committed["vectors"].as_object().cloned().unwrap_or_default();
        let r = recomputed["vectors"].as_object().cloned().unwrap_or_default();
        let mut diffs = Vec::new();
        for (k, rv) in &r {
            if c.get(k) != Some(rv) {
                diffs.push(format!("{k}: python={} rust={rv}", c.get(k).cloned().unwrap_or(Value::Null)));
            }
        }
        for k in c.keys() {
            if !r.contains_key(k) {
                diffs.push(format!("{k}: only in committed log"));
            }
        }
        panic!(
            "red log disagrees with tools/run_vectors.py (rerun `python3 -I tools/run_vectors.py --write`, or the two harnesses diverged):\n{}",
            diffs.join("\n")
        );
    }
}

#[test]
fn harness_guards_bite_their_controls() {
    let flipped = fx::run_controls();
    assert!(flipped.is_empty(), "matcher controls flipped (a harness guard is dead): {flipped:?}");
}

#[test]
fn refusal_enum_is_closed_classed_and_covered() {
    let codes = fx::load_json("refusal_codes.v0.json");
    let classes = codes["classes"].as_object().expect("classes");
    for (code, e) in codes["codes"].as_object().expect("codes") {
        let class = e["class"].as_str().unwrap_or("");
        assert!(classes.contains_key(class), "{code}: unknown retry class {class:?}");
        assert_eq!(
            e["clears_by_waiting"].as_bool(),
            Some(class == "wait_for_state"),
            "{code}: clears_by_waiting must be true exactly for wait_for_state"
        );
        assert!(e["plain"].as_str().map(|s| !s.is_empty()).unwrap_or(false), "{code}: no plain-language text");
    }
    // cbp / pub: these two never clear by waiting in Stage A.
    for code in ["CALENDAR_OVERLAP", "NON_REUSABLE_INTERVAL"] {
        assert_eq!(codes["codes"][code]["class"], "change_request", "{code}");
    }
    let (missing, unknown, stale) = fx::coverage();
    assert!(missing.is_empty(), "enum codes no vector exercises (and not declared uncovered): {missing:?}");
    assert!(unknown.is_empty(), "vectors expect codes outside the closed enum: {unknown:?}");
    assert!(stale.is_empty(), "codes declared uncovered are now used; remove the declaration: {stale:?}");
}

#[test]
fn no_hub_member_depends_on_the_fixture() {
    // HUB condition 2: dependency direction runs one way. Seen failing first via
    // the synthetic lock below, which adds the forbidden edge.
    let bad = "[[package]]\nname = \"web4-hub-daemon\"\nversion = \"0.1.0-alpha.0\"\ndependencies = [\n \"anyhow\",\n \"web4-hub-resource-fixture\",\n]\n\n[[package]]\nname = \"web4-hub-resource-fixture\"\nversion = \"0.1.0-alpha.0\"\n";
    assert_eq!(fx::lock_dependents(bad, "web4-hub-resource-fixture"), vec!["web4-hub-daemon".to_string()]);

    let lock_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.lock");
    let lock = std::fs::read_to_string(&lock_path).expect("hub/Cargo.lock");
    assert!(lock.contains("name = \"web4-hub-resource-fixture\""), "fixture not in the hub lock; the scan would be vacuous");
    let dependents = fx::lock_dependents(&lock, "web4-hub-resource-fixture");
    assert!(dependents.is_empty(), "hub members depend on the test fixture: {dependents:?}");
}

#[test]
fn fixture_crate_is_never_published() {
    // HUB condition 1.
    let manifest = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    assert!(manifest.lines().any(|l| l.trim() == "publish = false"), "Cargo.toml must say publish = false");
}

#[test]
#[ignore = "Stage A step 2: NOVA implements Engine and wires fx::fixture_engine(); then remove this ignore"]
fn conformance_against_fixture_engine() {
    let fixtures = fx::load_json("fixtures.json");
    let codes = fx::load_json("refusal_codes.v0.json");
    let mut failures = Vec::new();
    for v in fx::load_vectors() {
        let mut engine = fx::fixture_engine().expect("no fixture engine wired yet (step 2)");
        if let Some((i, why)) = fx::run_vector(&v, engine.as_mut(), &fixtures, &codes) {
            failures.push(format!("{} step {i}: {why}", v["id"]));
        }
    }
    assert!(failures.is_empty(), "{} vectors fail:\n{}", failures.len(), failures.join("\n"));
}
