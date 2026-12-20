//! `Map`: the same script of operations on the stand-in's and on the real crate's,
//! with what each step returns and leaves behind written to a log.
//!
//! The real crate is built with `preserve_order`. So the two logs are compared when
//! the stand-in has that feature too, which is the default. Without it, the
//! stand-in keeps its keys sorted, and its log is checked against lines that are
//! written here by hand: run `cargo test --no-default-features` for those.

// The same code for both crates: `mine::script()` and `theirs::script()`.
macro_rules! map_script {
    () => {
        use krate::map::Entry;
        use krate::{Map, Value, json};
        use std::fmt::Write;

        /// The map as JSON, and through each of its iterators.
        fn state(log: &mut String, step: &str, map: &Map<String, Value>) {
            let keys: Vec<&String> = map.keys().collect();
            let values: Vec<String> = map.values().map(Value::to_string).collect();
            let pairs: Vec<String> = map.iter().map(|(k, v)| format!("{k}:{v}")).collect();
            let mut by_reference = Vec::new();
            for (key, value) in map {
                by_reference.push(format!("{key}:{value}"));
            }
            assert_eq!(pairs, by_reference);
            assert_eq!(map.len(), keys.len());
            assert_eq!(map.is_empty(), keys.is_empty());
            writeln!(
                log,
                "{step}: {} len {} keys {keys:?} values {values:?}",
                Value::Object(map.clone()),
                map.len(),
            )
            .unwrap();
        }

        pub fn script() -> String {
            let mut log = String::new();
            let mut map: Map<String, Value> = Map::new();
            state(&mut log, "new", &map);

            // insert: a new key goes last (or to its sorted place), an old key keeps
            // its place and gives back its old value.
            for (key, value) in [("m", json!(1)), ("c", json!("two")), ("x", json!([3])), ("a", json!(null))] {
                writeln!(log, "insert {key}: {:?}", map.insert(key.to_string(), value)).unwrap();
            }
            state(&mut log, "inserted", &map);
            writeln!(log, "insert c again: {:?}", map.insert("c".to_string(), json!(2.5))).unwrap();
            writeln!(log, "insert m again: {:?}", map.insert(String::from("m"), json!({"k": 1}))).unwrap();
            state(&mut log, "overwritten", &map);

            // Reading.
            let owned = String::from("x");
            writeln!(
                log,
                "get: {:?} {:?} {:?} {:?}",
                map.get("c"),
                map.get("zz"),
                map.get(&owned),
                map.get(owned.as_str()),
            )
            .unwrap();
            writeln!(
                log,
                "contains_key: {} {} {} get_key_value: {:?} {:?}",
                map.contains_key("a"),
                map.contains_key("b"),
                map.contains_key(&owned),
                map.get_key_value("m"),
                map.get_key_value("nope"),
            )
            .unwrap();
            writeln!(log, "index: {} {} {}", map["c"], map[&owned], map[owned.as_str()]).unwrap();

            // Changing values in place.
            if let Some(value) = map.get_mut("c") {
                *value = json!("changed");
            }
            writeln!(log, "get_mut miss: {:?}", map.get_mut("nope")).unwrap();
            if let Some(Value::Array(items)) = map.get_mut(&owned) {
                items.push(json!(4));
            }
            map["a"] = json!("indexed");
            state(&mut log, "get_mut", &map);
            for value in map.values_mut() {
                if let Value::String(text) = value {
                    text.push('!');
                }
            }
            for (key, value) in map.iter_mut() {
                if key == "x" {
                    *value = json!([key.as_str(), "seen"]);
                }
            }
            for (key, value) in &mut map {
                if key.starts_with('m') {
                    value["k"] = json!(2);
                }
            }
            state(&mut log, "values_mut, iter_mut", &map);

            // entry
            writeln!(log, "entry new: {}", map.entry("e").or_insert(json!(0))).unwrap();
            writeln!(log, "entry old: {}", map.entry("c").or_insert(json!(0))).unwrap();
            writeln!(log, "entry String: {}", map.entry(String::from("f")).or_insert_with(|| json!([]))).unwrap();
            writeln!(log, "entry &String: {}", map.entry(&owned).or_insert_with(|| json!("unused"))).unwrap();
            *map.entry("count").or_insert(json!(0)) = json!(1);
            *map.entry("count").or_insert(json!(0)) = json!(2);
            map.entry("e").and_modify(|value| *value = json!("modified")).or_insert(json!("no"));
            map.entry("g").and_modify(|value| *value = json!("no")).or_insert(json!("added"));
            state(&mut log, "entry", &map);
            for key in ["c", "h"] {
                match map.entry(key) {
                    Entry::Occupied(mut entry) => {
                        writeln!(log, "occupied {} = {}", entry.key(), entry.get()).unwrap();
                        *entry.get_mut() = json!("through get_mut");
                        let old = entry.insert(json!("through insert"));
                        writeln!(log, "  was {old}").unwrap();
                    }
                    Entry::Vacant(entry) => {
                        writeln!(log, "vacant {}", entry.key()).unwrap();
                        let slot = entry.insert(json!([]));
                        slot.as_array_mut().unwrap().push(json!(1));
                    }
                }
            }
            let occupied = map.entry("c").key().clone();
            let vacant = map.entry("zz").key().clone();
            writeln!(log, "entry key: {occupied} {vacant}").unwrap();
            if let Entry::Occupied(entry) = map.entry("count") {
                *entry.into_mut() = json!(3);
            }
            if let Entry::Occupied(entry) = map.entry("g") {
                writeln!(log, "entry remove: {}", entry.remove()).unwrap();
            }
            state(&mut log, "entries", &map);

            // remove: as the real crate with `preserve_order`, the last entry moves
            // into the gap. shift_remove keeps the order. Sorted, both do the same.
            writeln!(log, "remove c: {:?}", map.remove("c")).unwrap();
            state(&mut log, "removed c", &map);
            writeln!(log, "remove c again: {:?}", map.remove("c")).unwrap();
            writeln!(log, "remove by &String: {:?}", map.remove(&owned)).unwrap();
            state(&mut log, "removed x", &map);
            writeln!(log, "remove_entry: {:?}", map.remove_entry("m")).unwrap();
            state(&mut log, "removed m", &map);
            for key in ["one", "two", "three", "four", "five"] {
                map.insert(key.to_string(), json!(key.len()));
            }
            state(&mut log, "refilled", &map);
            writeln!(log, "shift_remove two: {:?}", map.shift_remove("two")).unwrap();
            state(&mut log, "shift_removed", &map);
            writeln!(log, "shift_remove miss: {:?}", map.shift_remove(&owned)).unwrap();
            writeln!(log, "swap_remove a: {:?}", map.swap_remove("a")).unwrap();
            state(&mut log, "swap_removed", &map);
            writeln!(log, "shift_remove_entry: {:?}", map.shift_remove_entry("e")).unwrap();
            writeln!(log, "swap_remove_entry: {:?}", map.swap_remove_entry("one")).unwrap();
            state(&mut log, "entries removed", &map);
            let last = map.keys().next_back().cloned().unwrap();
            writeln!(log, "remove last: {:?}", map.remove(&last)).unwrap();
            state(&mut log, "last removed", &map);

            // retain, with the value to change.
            map.retain(|key, value| {
                if let Value::Number(_) = value {
                    *value = json!(format!("{key} kept"));
                }
                key.len() != 1
            });
            state(&mut log, "retained", &map);

            // extend, append, collect.
            let mut other = Map::new();
            other.insert("three".to_string(), json!("from other"));
            other.insert("new".to_string(), json!(true));
            other.insert("also".to_string(), json!(false));
            map.extend(other.clone());
            state(&mut log, "extended by a map", &map);
            map.extend(vec![("pair".to_string(), json!(1)), ("new".to_string(), json!(2))]);
            state(&mut log, "extended by pairs", &map);
            let mut more: Map<String, Value> = Map::new();
            more.insert("zeta".to_string(), json!(26));
            more.insert("pair".to_string(), json!("appended"));
            more.insert("alpha".to_string(), json!(1));
            map.append(&mut more);
            state(&mut log, "appended", &map);
            state(&mut log, "the other is left", &more);

            let collected: Map<String, Value> = vec![
                ("b".to_string(), json!(1)),
                ("a".to_string(), json!(2)),
                ("b".to_string(), json!(3)),
            ]
            .into_iter()
            .collect();
            state(&mut log, "collected", &collected);
            let copied: Map<String, Value> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            writeln!(log, "copied equal: {}", copied == map).unwrap();
            let upper: Map<String, Value> = map.clone().into_iter().map(|(k, v)| (k.to_uppercase(), v)).collect();
            state(&mut log, "into_iter collected", &upper);
            let listed: Vec<(String, Value)> = collected.clone().into_iter().collect();
            writeln!(log, "into_iter: {listed:?}").unwrap();
            let utf16: Map<String, Value> = "h€"
                .encode_utf16()
                .enumerate()
                .map(|(index, unit)| (index.to_string(), Value::from(unit)))
                .collect();
            state(&mut log, "collected from an iterator", &utf16);
            writeln!(log, "into_values: {:?}", collected.clone().into_values().collect::<Vec<Value>>()).unwrap();

            // The iterators from both ends.
            writeln!(
                log,
                "reversed: {:?} {:?} {:?}",
                map.keys().rev().collect::<Vec<_>>(),
                map.values().rev().map(Value::to_string).collect::<Vec<_>>(),
                map.iter().rev().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
            )
            .unwrap();
            writeln!(
                log,
                "searches: {} {} {:?} {:?}",
                map.keys().any(|key| key == "zeta"),
                map.values().all(|value| !value.is_null()),
                map.keys().next(),
                map.keys().cloned().collect::<Vec<String>>(),
            )
            .unwrap();

            // sort_keys
            map.sort_keys();
            state(&mut log, "sorted", &map);

            // Equality doesn't look at the order.
            let mut forward = Map::new();
            let mut backward = Map::new();
            for index in 0..6 {
                forward.insert(format!("k{index}"), json!(index));
                backward.insert(format!("k{}", 5 - index), json!(5 - index));
            }
            writeln!(log, "equal in any order: {} {}", forward == backward, backward == forward).unwrap();
            backward.insert("k0".to_string(), json!(0.0));
            writeln!(log, "unequal by a value: {}", forward == backward).unwrap();
            backward.insert("k0".to_string(), json!(0));
            backward.insert("k9".to_string(), json!(9));
            writeln!(log, "unequal by a key: {} {}", forward == backward, forward != backward).unwrap();
            writeln!(log, "values: {}", Value::Object(forward.clone()) == Value::Object(backward.clone())).unwrap();

            // Debug, Default, Clone, with_capacity, clear.
            writeln!(log, "debug: {collected:?}").unwrap();
            writeln!(log, "debug pretty: {collected:#?}").unwrap();
            let fresh: Map<String, Value> = Map::default();
            let roomy: Map<String, Value> = Map::with_capacity(16);
            writeln!(log, "default: {fresh:?} {} with_capacity: {roomy:?} {}", fresh.len(), roomy.is_empty()).unwrap();
            let copy = Map::clone(&map);
            map.clear();
            state(&mut log, "cleared", &map);
            state(&mut log, "the copy is whole", &copy);
            type Tree = Map<String, Value>;
            let mut tree = Tree::new();
            tree.insert("leaf".to_string(), Value::Object(Tree::new()));
            writeln!(log, "alias: {}", Value::from(tree)).unwrap();
            log
        }

        /// What indexing a missing key does.
        pub fn missing_key_panics() -> bool {
            std::panic::catch_unwind(|| {
                let map: Map<String, Value> = Map::new();
                map["missing"].is_null()
            })
            .is_err()
        }
    };
}

mod mine {
    use serde_json as krate;
    map_script!();
}

mod theirs {
    use real as krate;
    map_script!();
}

#[test]
fn a_missing_key_panics_in_both() {
    assert!(mine::missing_key_panics());
    assert!(theirs::missing_key_panics());
}

#[cfg(feature = "preserve_order")]
#[test]
fn the_script_runs_the_same_in_insertion_order() {
    let mine = mine::script();
    let theirs = theirs::script();
    for (mine, theirs) in mine.lines().zip(theirs.lines()) {
        assert_eq!(mine, theirs);
    }
    assert_eq!(mine, theirs);
    assert!(mine.lines().count() > 60);
    // A few lines by hand, so that the comparison is not of two wrongs.
    for line in [
        "inserted: {\"m\":1,\"c\":\"two\",\"x\":[3],\"a\":null} len 4 keys [\"m\", \"c\", \"x\", \"a\"] values [\"1\", \"\\\"two\\\"\", \"[3]\", \"null\"]\n",
        "insert c again: Some(String(\"two\"))\n",
        "overwritten: {\"m\":{\"k\":1},\"c\":2.5,\"x\":[3],\"a\":null} len 4 ",
        // `remove` moves the last entry into the gap: `h` to where `c` was, then
        // `count` to where `x` was, then `f` to where `m` was.
        "entries: {\"m\":{\"k\":2},\"c\":\"through insert\",\"x\":[\"x\",\"seen\"],\"a\":\"indexed!\",\"e\":\"modified\",\"f\":[],\"count\":3,\"h\":[1]} ",
        "removed c: {\"m\":{\"k\":2},\"h\":[1],\"x\":[\"x\",\"seen\"],\"a\":\"indexed!\",\"e\":\"modified\",\"f\":[],\"count\":3} ",
        "removed x: {\"m\":{\"k\":2},\"h\":[1],\"count\":3,\"a\":\"indexed!\",\"e\":\"modified\",\"f\":[]} ",
        "removed m: {\"f\":[],\"h\":[1],\"count\":3,\"a\":\"indexed!\",\"e\":\"modified\"} ",
        "refilled: {\"f\":[],\"h\":[1],\"count\":3,\"a\":\"indexed!\",\"e\":\"modified\",\"one\":3,\"two\":3,\"three\":5,\"four\":4,\"five\":4} ",
        // `shift_remove` closes the gap, and `swap_remove` fills it with the last.
        "shift_removed: {\"f\":[],\"h\":[1],\"count\":3,\"a\":\"indexed!\",\"e\":\"modified\",\"one\":3,\"three\":5,\"four\":4,\"five\":4} ",
        "swap_removed: {\"f\":[],\"h\":[1],\"count\":3,\"five\":4,\"e\":\"modified\",\"one\":3,\"three\":5,\"four\":4} ",
        "appended: {\"count\":\"count kept\",\"five\":\"five kept\",\"four\":\"four kept\",\"three\":\"from other\",\"new\":2,\"also\":false,\"pair\":\"appended\",\"zeta\":26,\"alpha\":1} ",
        "sorted: {\"alpha\":1,\"also\":false,\"count\":\"count kept\",\"five\":\"five kept\",\"four\":\"four kept\",\"new\":2,\"pair\":\"appended\",\"three\":\"from other\",\"zeta\":26} ",
        "collected: {\"b\":3,\"a\":2} len 2 ",
        "equal in any order: true true\n",
    ] {
        assert!(mine.contains(line), "{line:?} is not in:\n{mine}");
    }
}

#[cfg(not(feature = "preserve_order"))]
#[test]
fn the_script_runs_as_written_here_in_sorted_order() {
    let mine = mine::script();
    // The states of the map after the main steps, with the keys sorted. The real
    // crate without its `preserve_order` keeps a `BTreeMap`, which gives this order.
    for line in [
        "new: {} len 0 keys [] values []\n",
        "insert c: None\n",
        "inserted: {\"a\":null,\"c\":\"two\",\"m\":1,\"x\":[3]} len 4 keys [\"a\", \"c\", \"m\", \"x\"] values [\"null\", \"\\\"two\\\"\", \"1\", \"[3]\"]\n",
        "insert c again: Some(String(\"two\"))\n",
        "overwritten: {\"a\":null,\"c\":2.5,\"m\":{\"k\":1},\"x\":[3]} len 4 ",
        "get: Some(Number(2.5)) None Some(Array [Number(3)]) Some(Array [Number(3)])\n",
        "contains_key: true false true get_key_value: Some((\"m\", Object {\"k\": Number(1)})) None\n",
        "index: 2.5 [3] [3]\n",
        "get_mut: {\"a\":\"indexed\",\"c\":\"changed\",\"m\":{\"k\":1},\"x\":[3,4]} ",
        "values_mut, iter_mut: {\"a\":\"indexed!\",\"c\":\"changed!\",\"m\":{\"k\":2},\"x\":[\"x\",\"seen\"]} ",
        "entry new: 0\n",
        "entry old: \"changed!\"\n",
        "entry: {\"a\":\"indexed!\",\"c\":\"changed!\",\"count\":2,\"e\":\"modified\",\"f\":[],\"g\":\"added\",\"m\":{\"k\":2},\"x\":[\"x\",\"seen\"]} ",
        "occupied c = \"changed!\"\n",
        "vacant h\n",
        "entries: {\"a\":\"indexed!\",\"c\":\"through insert\",\"count\":3,\"e\":\"modified\",\"f\":[],\"h\":[1],\"m\":{\"k\":2},\"x\":[\"x\",\"seen\"]} ",
        "removed c: {\"a\":\"indexed!\",\"count\":3,\"e\":\"modified\",\"f\":[],\"h\":[1],\"m\":{\"k\":2},\"x\":[\"x\",\"seen\"]} ",
        "remove c again: None\n",
        "removed m: {\"a\":\"indexed!\",\"count\":3,\"e\":\"modified\",\"f\":[],\"h\":[1]} ",
        "refilled: {\"a\":\"indexed!\",\"count\":3,\"e\":\"modified\",\"f\":[],\"five\":4,\"four\":4,\"h\":[1],\"one\":3,\"three\":5,\"two\":3} ",
        "shift_removed: {\"a\":\"indexed!\",\"count\":3,\"e\":\"modified\",\"f\":[],\"five\":4,\"four\":4,\"h\":[1],\"one\":3,\"three\":5} ",
        "swap_removed: {\"count\":3,\"e\":\"modified\",\"f\":[],\"five\":4,\"four\":4,\"h\":[1],\"one\":3,\"three\":5} ",
        "entries removed: {\"count\":3,\"f\":[],\"five\":4,\"four\":4,\"h\":[1],\"three\":5} ",
        "remove last: Some(Number(5))\n",
        "retained: {\"count\":\"count kept\",\"five\":\"five kept\",\"four\":\"four kept\"} ",
        "extended by a map: {\"also\":false,\"count\":\"count kept\",\"five\":\"five kept\",\"four\":\"four kept\",\"new\":true,\"three\":\"from other\"} ",
        "appended: {\"alpha\":1,\"also\":false,\"count\":\"count kept\",\"five\":\"five kept\",\"four\":\"four kept\",\"new\":2,\"pair\":\"appended\",\"three\":\"from other\",\"zeta\":26} ",
        "the other is left: {} len 0 keys [] values []\n",
        "collected: {\"a\":2,\"b\":3} len 2 keys [\"a\", \"b\"] values [\"2\", \"3\"]\n",
        "copied equal: true\n",
        "into_iter: [(\"a\", Number(2)), (\"b\", Number(3))]\n",
        "collected from an iterator: {\"0\":104,\"1\":8364} ",
        "into_values: [Number(2), Number(3)]\n",
        "equal in any order: true true\n",
        "unequal by a value: false\n",
        "unequal by a key: false true\n",
        "debug: {\"a\": Number(2), \"b\": Number(3)}\n",
        "cleared: {} len 0 keys [] values []\n",
        "alias: {\"leaf\":{}}\n",
    ] {
        assert!(mine.contains(line), "{line:?} is not in:\n{mine}");
    }
    // Sorting changes nothing, since the keys are sorted all along.
    let appended = mine
        .lines()
        .find(|line| line.starts_with("appended: "))
        .unwrap();
    let sorted = mine
        .lines()
        .find(|line| line.starts_with("sorted: "))
        .unwrap();
    assert_eq!(&appended["appended: ".len()..], &sorted["sorted: ".len()..]);
    // And the real crate agrees on every step whose line doesn't show an order.
    let order_free = [
        "insert ",
        "get: ",
        "contains_key: ",
        "index: ",
        "get_mut miss: ",
        "entry new: ",
        "entry old: ",
        "entry String: ",
        "entry &String: ",
        "occupied ",
        "  was ",
        "vacant ",
        "entry remove: ",
        "remove c: ",
        "remove c again: ",
        "remove by &String: ",
        "remove_entry: ",
        "shift_remove two: ",
        "shift_remove miss: ",
        "swap_remove a: ",
        "shift_remove_entry: ",
        "swap_remove_entry: ",
        "copied equal: ",
        "equal in any order: ",
        "unequal by ",
        "values: ",
        "default: ",
        "alias: ",
    ];
    let theirs = theirs::script();
    let mut compared = 0;
    for (mine, theirs) in mine.lines().zip(theirs.lines()) {
        if order_free.iter().any(|start| mine.starts_with(start)) {
            assert_eq!(mine, theirs);
            compared += 1;
        }
    }
    assert!(compared > 30, "only {compared}");
}

#[cfg(not(feature = "preserve_order"))]
#[test]
fn sorted_objects_read_and_print_in_key_order() {
    use serde_json::{Value, json};
    let value: Value =
        serde_json::from_str(r#"{"b":1,"a":{"z":[],"y":{}},"B":2,"":3,"é":4,"aa":5}"#).unwrap();
    assert_eq!(
        value.to_string(),
        r#"{"":3,"B":2,"a":{"y":{},"z":[]},"aa":5,"b":1,"é":4}"#
    );
    assert_eq!(
        serde_json::to_string_pretty(&value).unwrap(),
        "{\n  \"\": 3,\n  \"B\": 2,\n  \"a\": {\n    \"y\": {},\n    \"z\": []\n  },\n  \"aa\": 5,\n  \"b\": 1,\n  \"é\": 4\n}"
    );
    assert_eq!(
        json!({"zebra": 1, "apple": {"m": 1, "b": 2}, "mango": [{"y": 1, "x": 2}]}).to_string(),
        r#"{"apple":{"b":2,"m":1},"mango":[{"x":2,"y":1}],"zebra":1}"#
    );
    let mut built = Value::Null;
    built["z"] = json!(1);
    built["a"] = json!(2);
    built["m"]["q"] = json!(3);
    built["m"]["b"] = json!(4);
    assert_eq!(built.to_string(), r#"{"a":2,"m":{"b":4,"q":3},"z":1}"#);
    let keys: Vec<&String> = built.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["a", "m", "z"]);
    // The same as the real crate's value once that is sorted.
    let mut theirs: real::Value =
        real::from_str(r#"{"b":1,"a":{"z":[],"y":{}},"B":2,"":3,"é":4,"aa":5}"#).unwrap();
    theirs.sort_all_objects();
    assert_eq!(value.to_string(), theirs.to_string());
}
