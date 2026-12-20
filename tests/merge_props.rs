//! Property tests of the semantic three-way merge (Git support G2, jouleon/jouleon#353):
//! independent changes are both applied, the merge is symmetric, and a value changed
//! differently on both sides is reported exactly once.
//!
//! The documents have the shape of a project file: scalars in nested objects, an id array of
//! objects (`parts`) and a number table that merges as one value.

use jouleon_library::merge::{merge3, merge3_resolved, Side};
use proptest::prelude::*;
use serde_json::{json, Value};

const PARTS: usize = 4;
const OP_KEYS: usize = 5;

/// Leaves that an edit can change: `op.k<i>`, `parts[p<i>].x`, `parts[p<i>].y`, `table`.
const LEAVES: usize = OP_KEYS + 2 * PARTS + 1;

fn base_doc(nums: &[f64], names: &[String]) -> Value {
    let op: serde_json::Map<String, Value> = (0..OP_KEYS)
        .map(|i| (format!("k{i}"), json!(nums[i])))
        .collect();
    let parts: Vec<Value> = (0..PARTS)
        .map(|i| json!({"id": format!("p{i}"), "x": nums[OP_KEYS + i], "y": names[i]}))
        .collect();
    json!({"name": "doc", "op": op, "parts": parts, "table": [1.0, 2.0, 3.0]})
}

/// Sets leaf `leaf` of `doc` to a value derived from `v` (always different from the base).
fn edit(doc: &mut Value, leaf: usize, v: f64) {
    if leaf < OP_KEYS {
        doc["op"][format!("k{leaf}")] = json!(1000.0 + v);
    } else if leaf < OP_KEYS + PARTS {
        doc["parts"][leaf - OP_KEYS]["x"] = json!(1000.0 + v);
    } else if leaf < OP_KEYS + 2 * PARTS {
        doc["parts"][leaf - OP_KEYS - PARTS]["y"] = json!(format!("edited {v}"));
    } else {
        doc["table"] = json!([1.0, 2.0, 3.0, 1000.0 + v]);
    }
}

fn leaf_path(leaf: usize) -> String {
    if leaf < OP_KEYS {
        format!("op.k{leaf}")
    } else if leaf < OP_KEYS + PARTS {
        format!("parts[p{}].x", leaf - OP_KEYS)
    } else if leaf < OP_KEYS + 2 * PARTS {
        format!("parts[p{}].y", leaf - OP_KEYS - PARTS)
    } else {
        "table".into()
    }
}

/// Sorts the `parts` array by id, so documents compare by content, not element order.
fn normalized(mut v: Value) -> Value {
    if let Some(parts) = v["parts"].as_array_mut() {
        parts.sort_by(|a, b| a["id"].as_str().cmp(&b["id"].as_str()));
    }
    v
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Owner {
    Nobody,
    Ours,
    Theirs,
}

fn owner() -> impl Strategy<Value = Owner> {
    prop_oneof![Just(Owner::Nobody), Just(Owner::Ours), Just(Owner::Theirs)]
}

#[derive(Debug, Clone)]
struct Case {
    base: Value,
    ours: Value,
    theirs: Value,
    expected: Value,
}

prop_compose! {
    fn independent_case()(
        nums in prop::collection::vec(-1e6f64..1e6, OP_KEYS + PARTS),
        names in prop::collection::vec("[a-z]{1,6}", PARTS),
        owners in prop::collection::vec(owner(), LEAVES),
        values in prop::collection::vec(0f64..1e3, LEAVES),
        ours_adds in any::<bool>(),
        theirs_adds in any::<bool>(),
        // Part removed by one side; only parts the other side does not edit.
        removed in prop::option::of((0..PARTS, any::<bool>())),
    ) -> Case {
        let base = base_doc(&nums, &names);
        let (mut ours, mut theirs, mut expected) = (base.clone(), base.clone(), base.clone());
        for (leaf, (o, v)) in owners.iter().zip(&values).enumerate() {
            match o {
                Owner::Nobody => {}
                Owner::Ours => { edit(&mut ours, leaf, *v); edit(&mut expected, leaf, *v); }
                Owner::Theirs => { edit(&mut theirs, leaf, *v); edit(&mut expected, leaf, *v); }
            }
        }
        if let Some((p, by_ours)) = removed {
            let id = format!("p{p}");
            let other_edits = [OP_KEYS + p, OP_KEYS + PARTS + p].iter().any(|&l| {
                owners[l] == if by_ours { Owner::Theirs } else { Owner::Ours }
            });
            if !other_edits {
                let drop = |d: &mut Value| d["parts"].as_array_mut().unwrap()
                    .retain(|e| e["id"] != json!(id));
                drop(if by_ours { &mut ours } else { &mut theirs });
                drop(&mut expected);
            }
        }
        if ours_adds {
            let e = json!({"id": "ours-new", "x": 1.0, "y": "o"});
            ours["parts"].as_array_mut().unwrap().push(e.clone());
            expected["parts"].as_array_mut().unwrap().push(e);
        }
        if theirs_adds {
            let e = json!({"id": "theirs-new", "x": 2.0, "y": "t"});
            theirs["parts"].as_array_mut().unwrap().insert(0, e.clone());
            expected["parts"].as_array_mut().unwrap().push(e);
        }
        Case { base, ours, theirs, expected }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn independent_changes_are_both_applied(c in independent_case()) {
        let m = merge3(&c.base, &c.ours, &c.theirs);
        prop_assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        prop_assert_eq!(normalized(m.value), normalized(c.expected));
    }

    #[test]
    fn merge_is_symmetric(c in independent_case()) {
        let a = merge3(&c.base, &c.ours, &c.theirs);
        let b = merge3(&c.base, &c.theirs, &c.ours);
        prop_assert_eq!(normalized(a.value), normalized(b.value));
        prop_assert_eq!(a.conflicts.len(), b.conflicts.len());
    }

    #[test]
    fn a_true_conflict_is_reported_exactly_once(
        c in independent_case(),
        leaf in 0..LEAVES,
        v_ours in 0f64..1e3,
        delta in 1f64..1e3,
    ) {
        // Both sides change `leaf` to different values, on top of the independent edits.
        let (mut ours, mut theirs) = (c.ours.clone(), c.theirs.clone());
        // The leaf's part must exist on both sides (it may have been removed by one).
        let part_of = |l: usize| (OP_KEYS..OP_KEYS + 2 * PARTS).contains(&l)
            .then(|| (l - OP_KEYS) % PARTS);
        let present = |d: &Value, p: usize| d["parts"].as_array().unwrap()
            .iter().any(|e| e["id"] == json!(format!("p{p}")));
        if let Some(p) = part_of(leaf) {
            prop_assume!(present(&ours, p) && present(&theirs, p));
        }
        let at = |d: &mut Value, v: f64| {
            if let Some(p) = part_of(leaf) {
                // Edit the element with id p<p> wherever it is in the array.
                let parts = d["parts"].as_array_mut().unwrap();
                let i = parts.iter().position(|e| e["id"] == json!(format!("p{p}"))).unwrap();
                let key = if leaf < OP_KEYS + PARTS { "x" } else { "y" };
                parts[i][key] = if key == "x" { json!(5000.0 + v) } else { json!(format!("c{v}")) };
            } else {
                edit(d, leaf, 5000.0 + v);
            }
        };
        at(&mut ours, v_ours);
        at(&mut theirs, v_ours + delta);
        let m = merge3(&c.base, &ours, &theirs);
        let paths: Vec<String> = m.conflicts.iter().map(|c| c.path.to_string()).collect();
        prop_assert_eq!(paths, vec![leaf_path(leaf)]);
        // Choosing a side completes the merge with that side's value.
        let r = merge3_resolved(&c.base, &ours, &theirs, &|_| Some(Side::Theirs));
        prop_assert!(r.conflicts.is_empty());
        let again = merge3_resolved(&c.base, &r.value, &theirs, &|_| None);
        prop_assert!(again.conflicts.is_empty());
        prop_assert_eq!(normalized(again.value), normalized(r.value.clone()));
    }
}
