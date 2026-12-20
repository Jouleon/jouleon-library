//! Semantic diff and three-way merge of JSON documents (Git support G2, jouleon/jouleon#353).
//!
//! Library record files (`library/parts/<id>.json`, [`crate::file::write_record`]) and project
//! files (`jouleon-io`) are canonical JSON. Two edits of the same file on two devices or two
//! branches are merged here **by meaning**, not line by line:
//!
//! - **Objects** merge key by key.
//! - **Arrays of objects with an id** (every element has a unique string under one of
//!   [`ID_KEYS`], e.g. the parts of a project or the symbols of a schematic) merge element by
//!   element, matched by that id; the position of an element does not matter.
//! - **Every other value** (numbers, strings, number tables, point lists) is one value: a
//!   change on one side wins over the unchanged other side; the same change on both sides is
//!   taken once; two different changes of the same value are a [`Conflict`].
//!
//! The functions work on [`serde_json::Value`] and know nothing about Git or files. The merge
//! never computes a value; it only chooses between the values of the three inputs.

use serde_json::{Map, Value};
use std::fmt;

/// Keys that identify an element of an array of objects, tried in this order. An array merges
/// element by element under the first key for which every element of the base, ours and theirs
/// array is an object with a string value there and no value occurs twice in one array.
pub const ID_KEYS: [&str; 3] = ["id", "name", "part"];

/// One step of a [`JsonPath`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PathSegment {
    /// Member of an object.
    Key(String),
    /// Element of an array of objects, identified by the value `id` under the key `key`
    /// (one of [`ID_KEYS`]).
    Item {
        /// The id key, e.g. `"id"`.
        key: String,
        /// The element's id, e.g. `"high_side"`.
        id: String,
    },
}

/// Location of a value in a JSON document, from the root.
///
/// Displayed as `study.operating_point.f_sw` or `parts[high_side].library_id`; that text is
/// also the key of a resolution ([`merge3_resolved`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct JsonPath(pub Vec<PathSegment>);

impl JsonPath {
    fn child_key(&self, key: &str) -> JsonPath {
        let mut p = self.0.clone();
        p.push(PathSegment::Key(key.to_string()));
        JsonPath(p)
    }

    fn child_item(&self, key: &str, id: &str) -> JsonPath {
        let mut p = self.0.clone();
        p.push(PathSegment::Item {
            key: key.to_string(),
            id: id.to_string(),
        });
        JsonPath(p)
    }

    /// The last object key of the path (the name of the changed quantity, e.g. `f_sw`), `None`
    /// for the root or a path that ends in an array element.
    pub fn leaf_key(&self) -> Option<&str> {
        match self.0.last() {
            Some(PathSegment::Key(k)) => Some(k),
            _ => None,
        }
    }
}

impl fmt::Display for JsonPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for seg in &self.0 {
            match seg {
                PathSegment::Key(k) => {
                    if !first {
                        f.write_str(".")?;
                    }
                    f.write_str(k)?;
                }
                PathSegment::Item { id, .. } => write!(f, "[{id}]")?,
            }
            first = false;
        }
        Ok(())
    }
}

/// One difference between two documents ([`diff`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// Where the value is.
    pub path: JsonPath,
    /// The value before; `None` if it was added.
    pub old: Option<Value>,
    /// The value after; `None` if it was removed.
    pub new: Option<Value>,
}

/// The differences from `old` to `new`, in document order (keys of `new` first, then keys only
/// in `old`; elements of id arrays by id). Objects and id arrays are compared member by member;
/// every other differing value is one [`Change`]. An added or removed object or array element
/// is one change with the whole value.
pub fn diff(old: &Value, new: &Value) -> Vec<Change> {
    let mut out = Vec::new();
    diff_into(&JsonPath::default(), old, new, &mut out);
    out
}

fn diff_into(path: &JsonPath, old: &Value, new: &Value, out: &mut Vec<Change>) {
    if old == new {
        return;
    }
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, vb) in b {
                match a.get(k) {
                    Some(va) => diff_into(&path.child_key(k), va, vb, out),
                    None => out.push(Change {
                        path: path.child_key(k),
                        old: None,
                        new: Some(vb.clone()),
                    }),
                }
            }
            for (k, va) in a {
                if !b.contains_key(k) {
                    out.push(Change {
                        path: path.child_key(k),
                        old: Some(va.clone()),
                        new: None,
                    });
                }
            }
        }
        (Value::Array(a), Value::Array(b)) => match id_key(&[a, b]) {
            Some(key) => {
                for eb in b {
                    let id = item_id(eb, key);
                    match a.iter().find(|ea| item_id(ea, key) == id) {
                        Some(ea) => diff_into(&path.child_item(key, id), ea, eb, out),
                        None => out.push(Change {
                            path: path.child_item(key, id),
                            old: None,
                            new: Some(eb.clone()),
                        }),
                    }
                }
                for ea in a {
                    let id = item_id(ea, key);
                    if !b.iter().any(|eb| item_id(eb, key) == id) {
                        out.push(Change {
                            path: path.child_item(key, id),
                            old: Some(ea.clone()),
                            new: None,
                        });
                    }
                }
            }
            None => out.push(Change {
                path: path.clone(),
                old: Some(old.clone()),
                new: Some(new.clone()),
            }),
        },
        _ => out.push(Change {
            path: path.clone(),
            old: Some(old.clone()),
            new: Some(new.clone()),
        }),
    }
}

/// Which side a conflict is resolved to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    /// The local version ("mine").
    Ours,
    /// The incoming version ("theirs").
    Theirs,
}

/// The same value was changed differently on both sides ([`merge3`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    /// Where the value is.
    pub path: JsonPath,
    /// The value in the common ancestor; `None` if both sides added it.
    pub base: Option<Value>,
    /// The local value; `None` if the local side removed it.
    pub ours: Option<Value>,
    /// The incoming value; `None` if the incoming side removed it.
    pub theirs: Option<Value>,
}

/// Result of a three-way merge.
#[derive(Debug, Clone, PartialEq)]
pub struct Merge {
    /// The merged document. At every unresolved conflict it holds the local (`ours`) value.
    pub value: Value,
    /// The unresolved conflicts, each exactly once, in document order. Empty: the merge is
    /// complete.
    pub conflicts: Vec<Conflict>,
}

/// Merges the changes from `base` to `ours` and from `base` to `theirs` (see the module
/// documentation). Changes to different values are both applied; a value changed differently
/// on both sides is a [`Conflict`] and keeps the `ours` value in [`Merge::value`].
pub fn merge3(base: &Value, ours: &Value, theirs: &Value) -> Merge {
    merge3_resolved(base, ours, theirs, &|_| None)
}

/// [`merge3`] with a choice per conflict: `resolve` returns the side to take, or `None` to
/// leave the conflict open. Typical use: the user picked "mine" or "theirs" for some paths
/// (keyed by the [`JsonPath`] text) and the merge runs again with those choices.
pub fn merge3_resolved(
    base: &Value,
    ours: &Value,
    theirs: &Value,
    resolve: &dyn Fn(&Conflict) -> Option<Side>,
) -> Merge {
    let mut m = Merger {
        conflicts: Vec::new(),
        resolve,
    };
    let value = m
        .merge(&JsonPath::default(), Some(base), Some(ours), Some(theirs))
        .unwrap_or(Value::Null);
    Merge {
        value,
        conflicts: m.conflicts,
    }
}

struct Merger<'a> {
    conflicts: Vec<Conflict>,
    resolve: &'a dyn Fn(&Conflict) -> Option<Side>,
}

impl Merger<'_> {
    /// Merges one value; `None` means "absent" (not added or removed).
    fn merge(
        &mut self,
        path: &JsonPath,
        base: Option<&Value>,
        ours: Option<&Value>,
        theirs: Option<&Value>,
    ) -> Option<Value> {
        if ours == theirs {
            return ours.cloned();
        }
        if ours == base {
            return theirs.cloned();
        }
        if theirs == base {
            return ours.cloned();
        }
        // Both sides changed the value, differently.
        match (base, ours, theirs) {
            (None | Some(Value::Object(_)), Some(Value::Object(o)), Some(Value::Object(t))) => {
                let b = base.and_then(Value::as_object);
                Some(Value::Object(self.merge_objects(path, b, o, t)))
            }
            (b, Some(Value::Array(o)), Some(Value::Array(t))) => {
                let empty = Vec::new();
                let b_arr = match b {
                    None => Some(&empty),
                    Some(Value::Array(a)) => Some(a),
                    Some(_) => None,
                };
                if let Some(b_arr) = b_arr {
                    if let Some(key) = id_key(&[b_arr, o, t]) {
                        return Some(Value::Array(self.merge_items(path, key, b_arr, o, t)));
                    }
                }
                self.conflict(path, base, ours, theirs)
            }
            _ => self.conflict(path, base, ours, theirs),
        }
    }

    fn conflict(
        &mut self,
        path: &JsonPath,
        base: Option<&Value>,
        ours: Option<&Value>,
        theirs: Option<&Value>,
    ) -> Option<Value> {
        let c = Conflict {
            path: path.clone(),
            base: base.cloned(),
            ours: ours.cloned(),
            theirs: theirs.cloned(),
        };
        match (self.resolve)(&c) {
            Some(Side::Ours) => ours.cloned(),
            Some(Side::Theirs) => theirs.cloned(),
            None => {
                let v = c.ours.clone();
                self.conflicts.push(c);
                v
            }
        }
    }

    fn merge_objects(
        &mut self,
        path: &JsonPath,
        base: Option<&Map<String, Value>>,
        ours: &Map<String, Value>,
        theirs: &Map<String, Value>,
    ) -> Map<String, Value> {
        let mut out = Map::new();
        let keys = ours
            .keys()
            .chain(theirs.keys().filter(|k| !ours.contains_key(*k)))
            .chain(
                base.into_iter()
                    .flat_map(|b| b.keys())
                    .filter(|k| !ours.contains_key(*k) && !theirs.contains_key(*k)),
            );
        for k in keys {
            let merged = self.merge(
                &path.child_key(k),
                base.and_then(|b| b.get(k)),
                ours.get(k),
                theirs.get(k),
            );
            if let Some(v) = merged {
                out.insert(k.clone(), v);
            }
        }
        out
    }

    fn merge_items(
        &mut self,
        path: &JsonPath,
        key: &str,
        base: &[Value],
        ours: &[Value],
        theirs: &[Value],
    ) -> Vec<Value> {
        let find = |list: &[Value], id: &str| -> Option<Value> {
            list.iter().find(|e| item_id(e, key) == id).cloned()
        };
        // Order: the local order, then elements only on the incoming side after their
        // predecessor there (at the front if none of their predecessors is kept), then
        // elements only in the base (removed on both sides: dropped below).
        let mut order: Vec<String> = ours.iter().map(|e| item_id(e, key).to_string()).collect();
        let mut prev: Option<String> = None;
        for e in theirs {
            let id = item_id(e, key).to_string();
            if !order.contains(&id) {
                let at = prev
                    .as_ref()
                    .and_then(|p| order.iter().position(|x| x == p))
                    .map_or(0, |i| i + 1);
                order.insert(at, id.clone());
            }
            prev = Some(id);
        }
        for e in base {
            let id = item_id(e, key).to_string();
            if !order.contains(&id) {
                order.push(id);
            }
        }
        let mut out = Vec::with_capacity(order.len());
        for id in &order {
            let (b, o, t) = (find(base, id), find(ours, id), find(theirs, id));
            if let Some(v) = self.merge(
                &path.child_item(key, id),
                b.as_ref(),
                o.as_ref(),
                t.as_ref(),
            ) {
                out.push(v);
            }
        }
        out
    }
}

/// The id of an element under `key` ("" if it has none; only called on checked arrays).
fn item_id<'v>(e: &'v Value, key: &str) -> &'v str {
    e.get(key).and_then(Value::as_str).unwrap_or("")
}

/// The first of [`ID_KEYS`] that identifies every element of all `arrays` uniquely within its
/// array; `None` if there is none or all arrays are empty.
fn id_key(arrays: &[&Vec<Value>]) -> Option<&'static str> {
    if arrays.iter().all(|a| a.is_empty()) {
        return None;
    }
    ID_KEYS.into_iter().find(|key| {
        arrays.iter().all(|a| {
            let mut seen = std::collections::BTreeSet::new();
            a.iter().all(|e| {
                e.as_object()
                    .and_then(|o| o.get(*key))
                    .and_then(Value::as_str)
                    .is_some_and(|id| seen.insert(id))
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn paths(m: &Merge) -> Vec<String> {
        m.conflicts.iter().map(|c| c.path.to_string()).collect()
    }

    #[test]
    fn path_text() {
        let p = JsonPath::default()
            .child_key("parts")
            .child_item("id", "high_side")
            .child_key("library_id");
        assert_eq!(p.to_string(), "parts[high_side].library_id");
        assert_eq!(p.leaf_key(), Some("library_id"));
        assert_eq!(JsonPath::default().to_string(), "");
    }

    #[test]
    fn independent_scalar_changes_merge() {
        let base = json!({"a": 1, "b": 2});
        let ours = json!({"a": 10, "b": 2});
        let theirs = json!({"a": 1, "b": 20});
        let m = merge3(&base, &ours, &theirs);
        assert!(m.conflicts.is_empty());
        assert_eq!(m.value, json!({"a": 10, "b": 20}));
    }

    #[test]
    fn same_value_changed_differently_is_one_conflict() {
        let base = json!({"a": 1});
        let m = merge3(&base, &json!({"a": 2}), &json!({"a": 3}));
        assert_eq!(paths(&m), ["a"]);
        assert_eq!(m.value, json!({"a": 2}));
        let c = &m.conflicts[0];
        assert_eq!(
            (c.base.clone(), c.ours.clone(), c.theirs.clone()),
            (Some(json!(1)), Some(json!(2)), Some(json!(3)))
        );
    }

    #[test]
    fn resolution_takes_the_chosen_side() {
        let base = json!({"a": 1, "b": 1});
        let ours = json!({"a": 2, "b": 2});
        let theirs = json!({"a": 3, "b": 3});
        let m = merge3_resolved(&base, &ours, &theirs, &|c| {
            (c.path.to_string() == "a").then_some(Side::Theirs)
        });
        assert_eq!(paths(&m), ["b"]);
        assert_eq!(m.value, json!({"a": 3, "b": 2}));
    }

    #[test]
    fn id_arrays_merge_by_id_regardless_of_position() {
        let base = json!({"parts": [{"id": "a", "v": 1}, {"id": "b", "v": 1}]});
        let ours = json!({"parts": [{"id": "b", "v": 1}, {"id": "a", "v": 2}]});
        let theirs =
            json!({"parts": [{"id": "a", "v": 1}, {"id": "b", "v": 3}, {"id": "c", "v": 0}]});
        let m = merge3(&base, &ours, &theirs);
        assert!(m.conflicts.is_empty(), "{:?}", m.conflicts);
        assert_eq!(
            m.value,
            json!({"parts": [{"id": "b", "v": 3}, {"id": "c", "v": 0}, {"id": "a", "v": 2}]})
        );
    }

    #[test]
    fn removed_on_one_side_and_changed_on_the_other_conflicts() {
        let base = json!({"parts": [{"id": "a", "v": 1}, {"id": "b", "v": 1}]});
        let ours = json!({"parts": [{"id": "b", "v": 1}]});
        let theirs = json!({"parts": [{"id": "a", "v": 5}, {"id": "b", "v": 1}]});
        let m = merge3(&base, &ours, &theirs);
        assert_eq!(paths(&m), ["parts[a]"]);
        assert_eq!(m.conflicts[0].ours, None);
        // Unresolved: ours (removed) stays.
        assert_eq!(m.value, json!({"parts": [{"id": "b", "v": 1}]}));
        // Resolved to theirs: the element comes back at its place.
        let r = merge3_resolved(&base, &ours, &theirs, &|_| Some(Side::Theirs));
        assert_eq!(
            r.value,
            json!({"parts": [{"id": "a", "v": 5}, {"id": "b", "v": 1}]})
        );
    }

    #[test]
    fn number_tables_are_one_value() {
        let base = json!({"t": [1.0, 2.0, 3.0]});
        let m = merge3(
            &base,
            &json!({"t": [1.0, 2.5, 3.0]}),
            &json!({"t": [1.0, 2.0, 3.5]}),
        );
        assert_eq!(paths(&m), ["t"]);
    }

    #[test]
    fn diff_lists_changes_by_path() {
        let old = json!({"name": "x", "op": {"f_sw": 2e5, "v_in": 48.0},
                         "parts": [{"id": "a", "lib": "p"}]});
        let new = json!({"name": "x", "op": {"f_sw": 2.5e5, "v_in": 48.0},
                         "parts": [{"id": "a", "lib": "q"}, {"id": "b", "lib": "p"}], "extra": 1});
        let d = diff(&old, &new);
        let mut text: Vec<String> = d.iter().map(|c| c.path.to_string()).collect();
        text.sort();
        assert_eq!(text, ["extra", "op.f_sw", "parts[a].lib", "parts[b]"]);
        let f_sw = d.iter().find(|c| c.path.to_string() == "op.f_sw").unwrap();
        assert_eq!(
            (f_sw.old.clone(), f_sw.new.clone()),
            (Some(json!(2e5)), Some(json!(2.5e5)))
        );
        let b = d.iter().find(|c| c.path.to_string() == "parts[b]").unwrap();
        assert_eq!(b.old, None);
        assert!(diff(&old, &old).is_empty());
    }
}
