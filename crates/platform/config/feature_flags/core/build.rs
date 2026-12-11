//! Generates `feature_flags_core::flags`: one `Flag` const per key declared in
//! the repository's `feature-flags.json`, so reading an undeclared flag is a
//! compile error. Each const carries only its key and hosted-dev fallback; a
//! binary holds the consts it uses, never the whole file.
//!
//! It also refuses a malformed file: keys sorted and unique, each a kebab-case
//! key whose const name is unique, each entry exactly `description`
//! (nonempty), `default` (bool) and optionally `dev` (bool).

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};
use std::fmt::{self, Write as _};
use std::path::PathBuf;

/// `feature-flags.json`, relative to this crate.
const DECLARATIONS: &str = "../../../../../feature-flags.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    description: String,
    #[expect(dead_code, reason = "flagPig's value; checked for shape only")]
    default: bool,
    dev: Option<bool>,
}

/// The file's entries in file order (a map would hide unsorted or repeated keys).
struct Entries(Vec<(String, Declaration)>);

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> Visitor<'de> for InOrder {
            type Value = Entries;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("an object of flag declarations")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Entries(entries))
            }
        }
        deserializer.deserialize_map(InOrder)
    }
}

/// `enable-activity-feed` -> `ENABLE_ACTIVITY_FEED`.
fn const_name(key: &str) -> String {
    key.to_ascii_uppercase().replace('-', "_")
}

fn is_flag_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_lowercase())
        && !key.ends_with('-')
        && !key.contains("--")
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn generate(json: &str) -> Result<String, String> {
    let Entries(entries) = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let mut out = String::new();
    let mut previous: Option<&str> = None;
    for (key, declaration) in &entries {
        if !is_flag_key(key) {
            return Err(format!("`{key}` is not a kebab-case flag key"));
        }
        if previous.is_some_and(|previous| previous >= key.as_str()) {
            return Err(format!(
                "`{key}` is out of order or repeated: keep keys sorted"
            ));
        }
        previous = Some(key);
        let description = declaration.description.trim();
        if description.is_empty() {
            return Err(format!("`{key}` has an empty description"));
        }
        let _ = writeln!(
            out,
            "#[doc = {description:?}]\npub const {}: Flag = Flag {{ key: {key:?}, dev: {:?} }};",
            const_name(key),
            declaration.dev,
        );
    }
    Ok(out)
}

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let path = manifest.join(DECLARATIONS);
    println!("cargo:rerun-if-changed={}", path.display());
    let json = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
    let flags =
        generate(&json).unwrap_or_else(|error| panic!("feature-flags.json is malformed: {error}"));
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("set by cargo")).join("flags.rs");
    std::fs::write(&out, flags)
        .unwrap_or_else(|error| panic!("cannot write {}: {error}", out.display()));
}
