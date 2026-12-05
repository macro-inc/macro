use super::member::method_prototypes;
use super::method_names::METHOD_NAMES;
use super::methods::data_method;

/// Every K-DATACALL row except Date's accessors, as section 3.3 lists them.
const SPEC_DATA_METHODS: [&str; 77] = [
    "at",
    "charAt",
    "charCodeAt",
    "codePointAt",
    "concat",
    "endsWith",
    "includes",
    "join",
    "localeCompare",
    "match",
    "matchAll",
    "normalize",
    "padEnd",
    "padStart",
    "repeat",
    "search",
    "slice",
    "split",
    "startsWith",
    "substring",
    "toLowerCase",
    "toUpperCase",
    "toLocaleLowerCase",
    "toLocaleUpperCase",
    "trim",
    "trimStart",
    "trimEnd",
    "toString",
    "toLocaleString",
    "toFixed",
    "toPrecision",
    "flat",
    "fill",
    "pop",
    "shift",
    "reverse",
    "toReversed",
    "toSpliced",
    "with",
    "splice",
    "keys",
    "values",
    "entries",
    "get",
    "set",
    "has",
    "delete",
    "clear",
    "add",
    "test",
    "exec",
    "toISOString",
    "toJSON",
    "toDateString",
    "toUTCString",
    "toLocaleDateString",
    "toLocaleTimeString",
    "indexOf",
    "lastIndexOf",
    "push",
    "unshift",
    "map",
    "flatMap",
    "filter",
    "find",
    "findLast",
    "some",
    "every",
    "findIndex",
    "findLastIndex",
    "forEach",
    "reduce",
    "reduceRight",
    "sort",
    "toSorted",
    "replace",
    "replaceAll",
];

#[test]
fn method_names_are_sorted_for_binary_search() {
    assert!(METHOD_NAMES.windows(2).all(|pair| pair[0].0 < pair[1].0));
}

#[test]
fn every_allowed_data_method_is_a_built_in_method() {
    for name in SPEC_DATA_METHODS {
        assert!(
            data_method(name).is_some(),
            "{name} is not in the data method table"
        );
        assert!(
            method_prototypes(name).is_some(),
            "{name} is not a built-in method of a data prototype"
        );
    }

    assert!(data_method("getFullYear").is_some());
    assert!(data_method("setHours").is_some());
    assert!(data_method("first").is_none());
    assert!(data_method("then").is_none());
    assert!(data_method("getter").is_none());
}

#[test]
fn reading_a_method_name_on_data_is_raw_and_other_names_are_data() {
    assert!(method_prototypes("at").is_some());
    assert!(method_prototypes("values").is_some());
    assert!(method_prototypes("link").is_some());
    assert!(method_prototypes("length").is_none());
    assert!(method_prototypes("size").is_none());
    assert!(method_prototypes("message").is_none());
    assert!(method_prototypes("name").is_none());
}
