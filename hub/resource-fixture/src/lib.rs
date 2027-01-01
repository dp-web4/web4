//! Governed compute Stage A: conformance vectors and harness (test-only).
//!
//! **A1 cooperative assurance; synthetic.** Nothing here touches a live key,
//! a real resource, hub-daemon, or `hub-lib`'s event registry. Design record:
//! `docs/research/2026-12-governed-compute/hub-grant-settlement-design.md`
//! (web4 #1080, merged `10b1303a9`), §5.
//!
//! The vectors are data (`vectors/`). This crate holds the harness that runs
//! them against an [`Engine`]. Step 1 (this crate as first landed) ships the
//! vectors, the harness and three families of deliberately wrong stubs. Every
//! vector must be seen failing against every stub before an implementation
//! exists. Step 2 (NOVA) implements [`Engine`] in this crate and wires
//! [`fixture_engine`]; the `#[ignore]`d conformance test then has to go green.
//!
//! The harness is mirrored in `tools/run_vectors.py`. The Rust test recomputes
//! the red log and requires exact agreement with `vectors/red_log.json`, which
//! the Python mirror wrote, so two independent implementations of the checker
//! semantics have to agree.

use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// The seam an implementation plugs into. One engine instance runs one vector:
/// `reset` with the resolved fixture (or `None` for fixture-free vectors), then
/// `apply` per step with the resolved op. Responses are JSON objects; the
/// response contract is in `README.md`.
pub trait Engine {
    fn name(&self) -> String;
    fn reset(&mut self, fixture: Option<&Value>);
    fn apply(&mut self, op: &Value) -> Value;
}

/// Step 2 wires the real fixture engine here. Until then there is none, and the
/// conformance test (ignored) fails loudly rather than passing vacuously.
pub fn fixture_engine() -> Option<Box<dyn Engine>> {
    None
}

pub const ECON: [&str; 7] = [
    "charged_total",
    "pool_free",
    "grant_free",
    "held",
    "expired_stranded",
    "discharged_adp",
    "dead_intervals",
];

const STOCK_PARTS: [&str; 5] = ["pool_free", "grant_free", "held", "expired_stranded", "discharged_adp"];

// ------------------------------------------------------------------ loading

pub fn vectors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("vectors")
}

pub fn load_json(name: &str) -> Value {
    let p = vectors_dir().join(name);
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", p.display()))
}

pub fn load_vectors() -> Vec<Value> {
    let dir = vectors_dir().join("rows");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("read_dir {}: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    names.sort();
    let mut out = Vec::new();
    for n in names {
        match load_json(&format!("rows/{n}")) {
            Value::Array(items) => out.extend(items),
            _ => panic!("rows/{n}: top level must be an array of vectors"),
        }
    }
    out
}

// ------------------------------------------------------------------ resolution

pub fn deep_merge(base: &Value, over: &Value) -> Value {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            let mut out = b.clone();
            for (k, v) in o {
                let merged = match b.get(k) {
                    Some(bv) => deep_merge(bv, v),
                    None => v.clone(),
                };
                out.insert(k.clone(), merged);
            }
            Value::Object(out)
        }
        _ => over.clone(),
    }
}

pub fn resolve_fixture(fixtures: &Value, name: &Value) -> Option<Value> {
    let name = name.as_str()?;
    let f = fixtures["fixtures"]
        .get(name)
        .unwrap_or_else(|| panic!("unknown fixture {name}"))
        .clone();
    match f.get("extends").and_then(|v| v.as_str()) {
        Some(parent) => {
            let p = resolve_fixture(fixtures, &json!(parent)).expect("parent fixture");
            let mut child = f.as_object().cloned().unwrap_or_default();
            child.remove("extends");
            Some(deep_merge(&p, &Value::Object(child)))
        }
        None => Some(f),
    }
}

pub fn resolve_op(fixture: Option<&Value>, op: &Value, prior_ops: &[Value]) -> Value {
    let mut op = op.clone();
    if op["kind"] == "petition_digest" {
        if let Some(step) = op.get("base_step").and_then(|v| v.as_u64()) {
            let raw = prior_ops[step as usize]["raw"].as_str().expect("base step raw");
            let mut base: Value = serde_json::from_str(raw).expect("base step raw parses");
            if let (Some(b), Some(set)) = (base.as_object_mut(), op["set"].as_object()) {
                for (k, v) in set {
                    b.insert(k.clone(), v.clone());
                }
            }
            // serde_json's default Map is ordered by key, matching Python's sort_keys=True.
            op = json!({"kind": "petition_digest", "raw": serde_json::to_string(&base).unwrap()});
        }
    }
    if let Some(fx) = fixture {
        if let Some(kind) = op["kind"].as_str() {
            if let Some(d) = fx.get("defaults").and_then(|d| d.get(kind)) {
                if !d.is_null() {
                    op = deep_merge(d, &op);
                }
            }
        }
    }
    op
}

// ------------------------------------------------------------------ matcher

pub struct Ctx {
    pub results: Vec<Value>,
    pub prev_state: Option<Value>,
}

fn get_path<'a>(mut v: &'a Value, path: &[String]) -> Option<&'a Value> {
    for p in path {
        v = v.as_object()?.get(p)?;
    }
    Some(v)
}

fn is_absent_marker(v: &Value) -> bool {
    match v.as_object() {
        Some(m) => m.len() == 1 && m.contains_key("$absent"),
        None => false,
    }
}

fn operator(exp: &Value) -> Option<(&str, &Value)> {
    let m = exp.as_object()?;
    if m.len() != 1 {
        return None;
    }
    let (k, v) = m.iter().next()?;
    if k.starts_with('$') {
        Some((k.as_str(), v))
    } else {
        None
    }
}

/// `None` on match, else a short reason. Equality is strict JSON equality
/// (an integer never equals a float or a boolean).
pub fn match_value(exp: &Value, act: &Value, path: &[String], ctx: &Ctx) -> Option<String> {
    let where_ = if path.is_empty() { "<root>".to_string() } else { path.join("/") };
    if let Some((op, arg)) = operator(exp) {
        return match op {
            "$present" => None,
            "$all" => {
                for e in arg.as_array().cloned().unwrap_or_default() {
                    if let Some(r) = match_value(&e, act, path, ctx) {
                        return Some(r);
                    }
                }
                None
            }
            "$contains" => {
                let needle = arg.as_str().unwrap_or("").to_lowercase();
                match act.as_str() {
                    Some(s) if s.to_lowercase().contains(&needle) => None,
                    _ => Some(format!("{where_}: {act} lacks {arg}")),
                }
            }
            "$not_in" => match act.as_str() {
                None => Some(format!("{where_}: not a string")),
                Some(s) => {
                    let s = s.to_lowercase();
                    let hit = arg
                        .as_array()
                        .map(|a| a.iter().any(|x| x.as_str().map(|x| x.to_lowercase()) == Some(s.clone())))
                        .unwrap_or(false);
                    if hit {
                        Some(format!("{where_}: {act} is a forbidden value"))
                    } else {
                        None
                    }
                }
            },
            "$in" => {
                if arg.as_array().map(|a| a.contains(act)).unwrap_or(false) {
                    None
                } else {
                    Some(format!("{where_}: {act} not in {arg}"))
                }
            }
            "$contains_item" => match act.as_array() {
                None => Some(format!("{where_}: not a list")),
                Some(items) => {
                    if items.iter().any(|a| match_value(arg, a, path, ctx).is_none()) {
                        None
                    } else {
                        Some(format!("{where_}: no matching item"))
                    }
                }
            },
            "$eq_step" | "$ne_step" => {
                let (step, p): (usize, Vec<String>) = match arg {
                    Value::Array(a) => (
                        a[0].as_u64().unwrap_or(u64::MAX) as usize,
                        a[1].as_str().unwrap_or("").split('.').map(String::from).collect(),
                    ),
                    other => (other.as_u64().unwrap_or(u64::MAX) as usize, path.to_vec()),
                };
                if step >= ctx.results.len() {
                    return Some(format!("{where_}: refers to a later step"));
                }
                match get_path(&ctx.results[step], &p) {
                    None => Some(format!("{where_}: step {step} has no {}", p.join("/"))),
                    Some(r) => {
                        let same = r == act;
                        if same == (op == "$eq_step") {
                            None
                        } else {
                            Some(format!("{where_}: {op} {step} failed"))
                        }
                    }
                }
            }
            "$eq_prev" => {
                if ctx.prev_state.as_ref() == Some(act) {
                    None
                } else {
                    Some(format!("{where_}: differs from previous state"))
                }
            }
            "$absent" => Some(format!("{where_}: must be absent")),
            other => Some(format!("{where_}: unknown operator {other}")),
        };
    }
    if let Value::Object(em) = exp {
        let am = match act.as_object() {
            Some(m) => m,
            None => return Some(format!("{where_}: expected object")),
        };
        for (k, v) in em {
            if is_absent_marker(v) {
                if am.contains_key(k) {
                    return Some(format!("{where_}/{k}: must be absent"));
                }
                continue;
            }
            let a = match am.get(k) {
                Some(a) => a,
                None => return Some(format!("{where_}/{k}: missing")),
            };
            let mut p = path.to_vec();
            p.push(k.clone());
            if let Some(r) = match_value(v, a, &p, ctx) {
                return Some(r);
            }
        }
        return None;
    }
    if exp != act {
        return Some(format!("{where_}: expected {exp}, got {act}"));
    }
    None
}

// ------------------------------------------------------------------ harness invariants

/// The per-step check: the vector's expectation plus invariants the harness
/// applies to every response (closed enum + retry class + explanation on every
/// refusal; integer conservation on every reported state; no economic movement
/// on a refusal or duplicate).
pub fn check_step(expect: &Value, resp: &Value, codes: &Value, ctx: &Ctx) -> Option<String> {
    let outcome = match resp.get("outcome").and_then(|o| o.as_str()) {
        Some(o) => o.to_string(),
        None => return Some("response has no string 'outcome'".into()),
    };
    if let Some(r) = match_value(expect, resp, &[], ctx) {
        return Some(r);
    }
    if outcome == "refused" {
        let code = resp.get("code").and_then(|c| c.as_str()).unwrap_or("");
        let entry = codes["codes"].get(code);
        if entry.is_none() {
            return Some(format!("refusal code {:?} is not in the closed enum (fail closed)", resp.get("code")));
        }
        let want = entry.and_then(|e| e.get("class")).cloned().unwrap_or(Value::Null);
        let got = resp.get("retry_class").cloned().unwrap_or(Value::Null);
        if got != want {
            return Some(format!("refusal {code} retry_class {got} != enum {want}"));
        }
        match resp.get("explanation").and_then(|e| e.as_str()) {
            Some(s) if !s.is_empty() => {}
            _ => return Some(format!("refusal {code} has no plain-language explanation")),
        }
    }
    if let Some(st) = resp.get("state").and_then(|s| s.as_object()) {
        if st.contains_key("charged_total") {
            let mut sum: u128 = 0;
            for k in STOCK_PARTS {
                match st.get(k).and_then(|v| if v.is_u64() { v.as_u64() } else { None }) {
                    Some(n) => sum += n as u128,
                    None => return Some("state quantities must all be integers".into()),
                }
            }
            let total = match st.get("charged_total").and_then(|v| if v.is_u64() { v.as_u64() } else { None }) {
                Some(n) => n as u128,
                None => return Some("state quantities must all be integers".into()),
            };
            if sum != total {
                return Some(format!("conservation broken: {sum} != charged_total {total}"));
            }
        }
        if outcome == "refused" || outcome == "duplicate" {
            if let Some(prev) = ctx.prev_state.as_ref().and_then(|p| p.as_object()) {
                for k in ECON {
                    if let (Some(a), Some(b)) = (st.get(k), prev.get(k)) {
                        if a != b {
                            return Some(format!("{outcome} moved {k}: {b} -> {a}"));
                        }
                    }
                }
            }
        }
    }
    None
}

/// First failing step and its reason, or `None` if the vector passes.
pub fn run_vector(vec: &Value, engine: &mut dyn Engine, fixtures: &Value, codes: &Value) -> Option<(usize, String)> {
    run(vec, engine, fixtures, codes, false).into_iter().next()
}

/// Every failing step (keep going after a failure). Shows where a guard sits.
pub fn failing_steps(vec: &Value, engine: &mut dyn Engine, fixtures: &Value, codes: &Value) -> Vec<usize> {
    run(vec, engine, fixtures, codes, true).into_iter().map(|(i, _)| i).collect()
}

fn run(vec: &Value, engine: &mut dyn Engine, fixtures: &Value, codes: &Value, keep_going: bool) -> Vec<(usize, String)> {
    let fixture = resolve_fixture(fixtures, &vec["fixture"]);
    engine.reset(fixture.as_ref());
    let mut ctx = Ctx { results: Vec::new(), prev_state: None };
    let mut ops: Vec<Value> = Vec::new();
    let mut failed = Vec::new();
    let steps = vec["steps"].as_array().cloned().unwrap_or_default();
    for (i, step) in steps.iter().enumerate() {
        let op = resolve_op(fixture.as_ref(), &step["op"], &ops);
        ops.push(op.clone());
        let resp = engine.apply(&op);
        if let Some(reason) = check_step(&step["expect"], &resp, codes, &ctx) {
            failed.push((i, reason));
            if !keep_going {
                return failed;
            }
        }
        let st = resp.get("state").filter(|s| s.is_object()).cloned();
        ctx.results.push(if resp.is_object() { resp } else { json!({}) });
        if st.is_some() {
            ctx.prev_state = st;
        }
    }
    failed
}

// ------------------------------------------------------------------ stubs

/// Returns `unimplemented` for everything.
pub struct NullStub;
impl Engine for NullStub {
    fn name(&self) -> String {
        "null".into()
    }
    fn reset(&mut self, _: Option<&Value>) {}
    fn apply(&mut self, _: &Value) -> Value {
        json!({"outcome": "unimplemented"})
    }
}

/// Says yes to everything, in the right shape. Fails wherever a guard is expected.
pub struct HappyPathStub;
impl Engine for HappyPathStub {
    fn name(&self) -> String {
        "happy_path".into()
    }
    fn reset(&mut self, _: Option<&Value>) {}
    fn apply(&mut self, op: &Value) -> Value {
        let (outcome, event) = match op["kind"].as_str().unwrap_or("") {
            "charge" => ("accepted", Some("CapacityCharged")),
            "reserve" => ("accepted", Some("ResourceReserved")),
            "claim" => ("accepted", Some("DispatchClaimed")),
            "settle" => ("accepted", Some("ResourceSettled")),
            "release" => ("accepted", Some("ReservationReleased")),
            "allocator_status" => ("accepted", Some("ReservationUncertain")),
            "deliver_notice" | "ack_notice" => ("accepted", None),
            "dispatch" => ("dispatched", None),
            "replay" => ("replayed", None),
            "concurrent" => ("concurrent", None),
            _ => ("ok", None),
        };
        let mut m = Map::new();
        m.insert("outcome".into(), json!(outcome));
        if let Some(e) = event {
            m.insert("event".into(), json!(e));
        }
        Value::Object(m)
    }
}

/// Refuses everything with one fixed, well-formed code.
pub struct RefuseAllStub {
    pub code: String,
    class: Value,
    plain: Value,
}
impl RefuseAllStub {
    pub fn new(code: &str, codes: &Value) -> Self {
        let e = &codes["codes"][code];
        RefuseAllStub { code: code.into(), class: e["class"].clone(), plain: e["plain"].clone() }
    }
}
impl Engine for RefuseAllStub {
    fn name(&self) -> String {
        format!("refuse_all:{}", self.code)
    }
    fn reset(&mut self, _: Option<&Value>) {}
    fn apply(&mut self, _: &Value) -> Value {
        json!({"outcome": "refused", "code": self.code, "retry_class": self.class, "explanation": self.plain})
    }
}

pub fn stubs(codes: &Value) -> Vec<Box<dyn Engine>> {
    let mut out: Vec<Box<dyn Engine>> = vec![Box::new(NullStub), Box::new(HappyPathStub)];
    let mut names: Vec<String> = codes["codes"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    names.sort();
    for c in names {
        out.push(Box::new(RefuseAllStub::new(&c, codes)));
    }
    out
}

/// Recompute the red log (same shape as `vectors/red_log.json`).
pub fn red_log() -> Value {
    let fixtures = load_json("fixtures.json");
    let codes = load_json("refusal_codes.v0.json");
    let mut vectors = Map::new();
    for v in load_vectors() {
        let mut entry = Map::new();
        for mut s in stubs(&codes) {
            let first = run_vector(&v, s.as_mut(), &fixtures, &codes).map(|(i, _)| json!(i)).unwrap_or(Value::Null);
            entry.insert(s.name(), first);
        }
        let happy = failing_steps(&v, &mut HappyPathStub, &fixtures, &codes);
        entry.insert("happy_path_failing_steps".into(), json!(happy));
        vectors.insert(v["id"].as_str().expect("vector id").to_string(), Value::Object(entry));
    }
    json!({
        "label": "A1 cooperative assurance; synthetic",
        "doc": "First failing step per vector per stub. Every vector must fail against every stub. Generated by tools/run_vectors.py; recomputed by the Rust harness, which must agree.",
        "vectors": Value::Object(vectors),
    })
}

// ------------------------------------------------------------------ controls and coverage

fn subst(v: &Value, name: &str, with: &Value) -> Value {
    match v {
        Value::String(s) if s == name => with.clone(),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), subst(x, name, with))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(|x| subst(x, name, with)).collect()),
        other => other.clone(),
    }
}

/// Names of matcher controls whose verdict flipped (empty = harness guards hold).
pub fn run_controls() -> Vec<String> {
    let codes = load_json("refusal_codes.v0.json");
    let c = load_json("matcher_controls.json");
    let mut flipped = Vec::new();
    for case in c["cases"].as_array().cloned().unwrap_or_default() {
        let exp = subst(&case["expect"], "$label_expectation", &c["label_expectation"]);
        let prev = case.get("prev_state").filter(|p| !p.is_null()).cloned();
        let ctx = Ctx { results: Vec::new(), prev_state: prev };
        let failed = check_step(&exp, &case["response"], &codes, &ctx).is_some();
        if failed != (case["must"] == "fail") {
            flipped.push(case["name"].as_str().unwrap_or("?").to_string());
        }
    }
    flipped
}

fn codes_used(v: &Value, out: &mut std::collections::BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            match m.get("code") {
                Some(Value::String(s)) => {
                    out.insert(s.clone());
                }
                Some(Value::Object(o)) => {
                    if let Some(Value::Array(a)) = o.get("$in") {
                        for x in a {
                            if let Some(s) = x.as_str() {
                                out.insert(s.to_string());
                            }
                        }
                    }
                }
                _ => {}
            }
            for x in m.values() {
                codes_used(x, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                codes_used(x, out);
            }
        }
        _ => {}
    }
}

/// (codes no vector expects and none declared uncovered, codes used but not in
/// the enum, codes declared uncovered that a vector now uses).
pub fn coverage() -> (Vec<String>, Vec<String>, Vec<String>) {
    use std::collections::BTreeSet;
    let codes = load_json("refusal_codes.v0.json");
    let mut used = BTreeSet::new();
    for v in load_vectors() {
        for s in v["steps"].as_array().cloned().unwrap_or_default() {
            codes_used(&s["expect"], &mut used);
        }
    }
    let all: BTreeSet<String> = codes["codes"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    let declared: BTreeSet<String> = codes["uncovered_in_stage_a"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    let missing = all.iter().filter(|c| !used.contains(*c) && !declared.contains(*c)).cloned().collect();
    let unknown = used.iter().filter(|c| !all.contains(*c)).cloned().collect();
    let stale = declared.iter().filter(|c| used.contains(*c)).cloned().collect();
    (missing, unknown, stale)
}

/// Packages in a Cargo.lock whose `dependencies` list names `target`.
/// Lock files list every package transitively, so an empty answer for the hub
/// lock means no member reaches the fixture by any path.
pub fn lock_dependents(lock: &str, target: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut name = String::new();
    let mut in_deps = false;
    for line in lock.lines() {
        let t = line.trim();
        if t == "[[package]]" {
            name.clear();
            in_deps = false;
        } else if let Some(rest) = t.strip_prefix("name = ") {
            name = rest.trim_matches('"').to_string();
        } else if t.starts_with("dependencies = [") {
            in_deps = true;
        } else if in_deps && t == "]" {
            in_deps = false;
        } else if in_deps {
            let dep = t.trim_end_matches(',').trim_matches('"');
            let dep_name = dep.split(' ').next().unwrap_or("");
            if dep_name == target {
                out.push(name.clone());
            }
        }
    }
    out
}
