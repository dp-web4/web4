#!/usr/bin/env python3
"""Stage A vector harness, Python mirror (stdlib only).

The Rust harness in ../src/lib.rs is the authority CI runs. This mirror exists
so a seat without a Rust toolchain can see every vector red against the stubs,
and so the red log is computed by two independent implementations: the Rust
test recomputes it and requires byte-equal agreement with vectors/red_log.json.

    python3 -I tools/run_vectors.py            # print the red table
    python3 -I tools/run_vectors.py --write    # also rewrite vectors/red_log.json

Label: A1 cooperative assurance; synthetic.
"""
import copy
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
VEC = os.path.join(os.path.dirname(HERE), "vectors")

ECON = ["charged_total", "pool_free", "grant_free", "held", "expired_stranded", "discharged_adp", "dead_intervals"]
HAPPY = {
    "charge": ("accepted", "CapacityCharged"),
    "reserve": ("accepted", "ResourceReserved"),
    "claim": ("accepted", "DispatchClaimed"),
    "settle": ("accepted", "ResourceSettled"),
    "release": ("accepted", "ReservationReleased"),
    "allocator_status": ("accepted", "ReservationUncertain"),
    "deliver_notice": ("accepted", None),
    "ack_notice": ("accepted", None),
    "dispatch": ("dispatched", None),
    "replay": ("replayed", None),
    "concurrent": ("concurrent", None),
}


def load(name):
    with open(os.path.join(VEC, name), encoding="utf-8") as f:
        return json.load(f)


def load_vectors():
    rows = os.path.join(VEC, "rows")
    out = []
    for fn in sorted(os.listdir(rows)):
        if fn.endswith(".json"):
            with open(os.path.join(rows, fn), encoding="utf-8") as f:
                out.extend(json.load(f))
    return out


def deep_merge(base, over):
    if isinstance(base, dict) and isinstance(over, dict):
        out = dict(base)
        for k, v in over.items():
            out[k] = deep_merge(base.get(k), v) if k in base else copy.deepcopy(v)
        return out
    return copy.deepcopy(over)


def resolve_fixture(fixtures, name):
    if name is None:
        return None
    f = fixtures["fixtures"][name]
    if "extends" in f:
        parent = resolve_fixture(fixtures, f["extends"])
        f = deep_merge(parent, {k: v for k, v in f.items() if k != "extends"})
    return f


def resolve_op(fixture, op, prior_ops):
    op = copy.deepcopy(op)
    if op.get("kind") == "petition_digest" and "base_step" in op:
        base = json.loads(prior_ops[op["base_step"]]["raw"])
        base.update(op["set"])
        op = {"kind": "petition_digest", "raw": json.dumps(base, separators=(",", ":"), sort_keys=True)}
    if fixture is not None:
        d = fixture.get("defaults", {}).get(op.get("kind"))
        if d is not None:
            op = deep_merge(d, op)
    return op


# ---------------------------------------------------------------- matcher
def seq(a, b):
    """Strict JSON equality, as serde_json: 1 != 1.0 != True."""
    if type(a) is not type(b):
        return False
    if isinstance(a, dict):
        return a.keys() == b.keys() and all(seq(a[k], b[k]) for k in a)
    if isinstance(a, list):
        return len(a) == len(b) and all(seq(x, y) for x, y in zip(a, b))
    return a == b


def get_path(obj, path):
    for p in path:
        if isinstance(obj, dict) and p in obj:
            obj = obj[p]
        else:
            return (False, None)
    return (True, obj)


def match(exp, act, path, ctx):
    """Return None on match, else a short failure string."""
    where = "/".join(path) or "<root>"
    if isinstance(exp, dict) and len(exp) == 1 and next(iter(exp)).startswith("$"):
        op, arg = next(iter(exp.items()))
        if op == "$present":
            return None
        if op == "$all":
            for e in arg:
                r = match(e, act, path, ctx)
                if r:
                    return r
            return None
        if op == "$contains":
            return None if isinstance(act, str) and arg.lower() in act.lower() else f"{where}: {act!r} lacks {arg!r}"
        if op == "$not_in":
            if not isinstance(act, str):
                return f"{where}: not a string"
            return None if act.lower() not in [a.lower() for a in arg] else f"{where}: {act!r} is a forbidden value"
        if op == "$in":
            return None if any(seq(act, x) for x in arg) else f"{where}: {act!r} not in {arg!r}"
        if op == "$contains_item":
            if not isinstance(act, list):
                return f"{where}: not a list"
            return None if any(match(arg, a, path, ctx) is None for a in act) else f"{where}: no matching item"
        if op in ("$eq_step", "$ne_step"):
            if isinstance(arg, list):
                step, p = arg[0], arg[1].split(".")
            else:
                step, p = arg, path
            if step >= len(ctx["results"]):
                return f"{where}: refers to a later step"
            ok, ref = get_path(ctx["results"][step], p)
            if not ok:
                return f"{where}: step {step} has no {'/'.join(p)}"
            same = seq(ref, act)
            return None if same == (op == "$eq_step") else f"{where}: {op} {step} failed"
        if op == "$eq_prev":
            return None if seq(act, ctx["prev_state"]) else f"{where}: differs from previous state"
        if op == "$absent":
            return f"{where}: must be absent"
        return f"{where}: unknown operator {op}"
    if isinstance(exp, dict):
        if not isinstance(act, dict):
            return f"{where}: expected object, got {type(act).__name__}"
        for k, v in exp.items():
            if isinstance(v, dict) and list(v.keys()) == ["$absent"]:
                if k in act:
                    return f"{where}/{k}: must be absent"
                continue
            if k not in act:
                return f"{where}/{k}: missing"
            r = match(v, act[k], path + [k], ctx)
            if r:
                return r
        return None
    if not seq(exp, act):
        return f"{where}: expected {exp!r}, got {act!r}"
    return None


# ---------------------------------------------------------------- harness invariants
def check_step(expect, resp, codes, ctx):
    if not isinstance(resp, dict) or not isinstance(resp.get("outcome"), str):
        return "response has no string 'outcome'"
    r = match(expect, resp, [], ctx)
    if r:
        return r
    if resp["outcome"] == "refused":
        code = resp.get("code")
        if code not in codes["codes"]:
            return f"refusal code {code!r} is not in the closed enum (fail closed)"
        want = codes["codes"].get(code, {}).get("class")
        if resp.get("retry_class") != want:
            return f"refusal {code} retry_class {resp.get('retry_class')!r} != enum {want!r}"
        if not isinstance(resp.get("explanation"), str) or not resp["explanation"]:
            return f"refusal {code} has no plain-language explanation"
    st = resp.get("state")
    if isinstance(st, dict) and "charged_total" in st:
        parts = [st.get(k) for k in ("pool_free", "grant_free", "held", "expired_stranded", "discharged_adp")]
        if not all(type(p) is int and p >= 0 for p in parts + [st["charged_total"]]):
            return "state quantities must all be integers"
        if sum(parts) != st["charged_total"]:
            return f"conservation broken: {sum(parts)} != charged_total {st['charged_total']}"
    if resp["outcome"] in ("refused", "duplicate") and isinstance(st, dict) and isinstance(ctx["prev_state"], dict):
        for k in ECON:
            if k in st and k in ctx["prev_state"] and not seq(st[k], ctx["prev_state"][k]):
                return f"{resp['outcome']} moved {k}: {ctx['prev_state'][k]} -> {st[k]}"
    return None


def run_vector(vec, engine, fixtures, codes, keep_going=False):
    """Return None if the vector passes, else (first_failing_step, reason).

    keep_going=True checks every step and returns the list of failing step
    indexes instead (used to show where a guard sits, not just setup)."""
    fixture = resolve_fixture(fixtures, vec.get("fixture"))
    engine.reset(fixture)
    ctx = {"results": [], "prev_state": None}
    ops, failed = [], []
    for i, step in enumerate(vec["steps"]):
        op = resolve_op(fixture, step["op"], ops)
        ops.append(op)
        resp = engine.apply(op)
        reason = check_step(step["expect"], resp, codes, ctx)
        if reason:
            if not keep_going:
                return (i, reason)
            failed.append(i)
        ctx["results"].append(resp if isinstance(resp, dict) else {})
        if isinstance(resp, dict) and isinstance(resp.get("state"), dict):
            ctx["prev_state"] = resp["state"]
    return failed if keep_going else None


# ---------------------------------------------------------------- stubs
class NullStub:
    name = "null"
    def reset(self, fixture): pass
    def apply(self, op): return {"outcome": "unimplemented"}


class HappyPathStub:
    """Says yes to everything, in the right shape. Fails wherever a guard is expected."""
    name = "happy_path"
    def reset(self, fixture): pass
    def apply(self, op):
        outcome, event = HAPPY.get(op.get("kind"), ("ok", None))
        r = {"outcome": outcome}
        if event:
            r["event"] = event
        return r


class RefuseAllStub:
    """Refuses everything with one fixed, well-formed code."""
    def __init__(self, code, codes):
        self.code = code
        self.cls = codes["codes"][code]["class"]
        self.plain = codes["codes"][code]["plain"]
        self.name = "refuse_all:" + code
    def reset(self, fixture): pass
    def apply(self, op):
        return {"outcome": "refused", "code": self.code, "retry_class": self.cls, "explanation": self.plain}


def stubs(codes):
    return [NullStub(), HappyPathStub()] + [RefuseAllStub(c, codes) for c in sorted(codes["codes"])]


def red_log():
    fixtures, codes, vectors = load("fixtures.json"), load("refusal_codes.v0.json"), load_vectors()
    log = {"label": "A1 cooperative assurance; synthetic",
           "doc": "First failing step per vector per stub. Every vector must fail against every stub. Generated by tools/run_vectors.py; recomputed by the Rust harness, which must agree.",
           "vectors": {}}
    for v in vectors:
        entry = {}
        for s in stubs(codes):
            res = run_vector(v, s, fixtures, codes)
            entry[s.name] = None if res is None else res[0]
        entry["happy_path_failing_steps"] = run_vector(v, HappyPathStub(), fixtures, codes, keep_going=True)
        log["vectors"][v["id"]] = entry
    return log, vectors


def codes_used(obj, out):
    if isinstance(obj, dict):
        c = obj.get("code")
        if isinstance(c, str):
            out.add(c)
        elif isinstance(c, dict) and "$in" in c:
            out.update(c["$in"])
        for v in obj.values():
            codes_used(v, out)
    elif isinstance(obj, list):
        for v in obj:
            codes_used(v, out)
    return out


def coverage(codes, vectors):
    """Codes no vector expects, minus those explicitly declared uncovered; plus unknown codes."""
    used = codes_used([s["expect"] for v in vectors for s in v["steps"]], set())
    declared = set(codes.get("uncovered_in_stage_a", {}))
    missing = sorted(set(codes["codes"]) - used - declared)
    unknown = sorted(used - set(codes["codes"]))
    stale = sorted(declared & used)
    return missing, unknown, stale


def subst(obj, name, value):
    if obj == name:
        return copy.deepcopy(value)
    if isinstance(obj, dict):
        return {k: subst(v, name, value) for k, v in obj.items()}
    if isinstance(obj, list):
        return [subst(v, name, value) for v in obj]
    return obj


def run_controls(codes):
    """Return the names of matcher controls whose verdict flipped."""
    c = load("matcher_controls.json")
    flipped = []
    for case in c["cases"]:
        exp = subst(case["expect"], "$label_expectation", c["label_expectation"])
        ctx = {"results": [], "prev_state": case.get("prev_state")}
        failed = check_step(exp, case["response"], codes, ctx) is not None
        if failed != (case["must"] == "fail"):
            flipped.append(case["name"])
    return flipped


def main():
    log, vectors = red_log()
    green = []
    print(f"{'vector':52} {'steps':>5} {'null':>5} {'happy':>5} {'refuse_all (min..max)':>22}  happy fails at (keep-going)")
    for v in vectors:
        e = log["vectors"][v["id"]]
        ra = [x for k, x in e.items() if k.startswith("refuse_all:")]
        firsts = {k: x for k, x in e.items() if k != "happy_path_failing_steps"}
        if any(x is None for x in firsts.values()):
            green.append((v["id"], [k for k, x in firsts.items() if x is None]))
        if not [i for i in e["happy_path_failing_steps"] if i > 0]:
            green.append((v["id"], "happy_path fails only at setup step 0"))
        ra_s = "GREEN" if any(x is None for x in ra) else f"{min(ra)}..{max(ra)}"
        print(f"{v['id']:52} {len(v['steps']):5} {str(e['null']):>5} {str(e['happy_path']):>5} {ra_s:>22}  {e['happy_path_failing_steps']}")
    print(f"\n{len(vectors)} vectors, {sum(len(v['steps']) for v in vectors)} steps, {2 + len(load('refusal_codes.v0.json')['codes'])} stubs")
    missing, unknown, stale = coverage(load("refusal_codes.v0.json"), vectors)
    print(f"enum coverage: missing={missing} unknown={unknown} declared-uncovered-but-used={stale}")
    flipped = run_controls(load("refusal_codes.v0.json"))
    print(f"matcher controls: {len(load('matcher_controls.json')['cases'])} cases, flipped={flipped}")
    if flipped:
        green.append(("matcher_controls", flipped))
    if missing or unknown or stale:
        green.append(("coverage", missing, unknown, stale))
    if green:
        print("VACUOUS (passes a stub):", green)
    else:
        print("every vector RED against every stub")
    if "--write" in sys.argv:
        with open(os.path.join(VEC, "red_log.json"), "w", encoding="utf-8") as f:
            json.dump(log, f, indent=1, sort_keys=True)
            f.write("\n")
    return 1 if green else 0


if __name__ == "__main__":
    sys.exit(main())
