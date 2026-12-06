//! The VM tests' job runs every `macro-box*` check the flake defines, so a
//! new guest check can't be left out of CI by accident.

#[test]
fn every_macro_box_check_in_the_flake_runs() {
    let flake = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../nix/macro-box/macro-box.nix"
    ))
    .expect("read macro-box.nix");
    let (_, checks) = flake
        .split_once("checks = lib.optionalAttrs")
        .expect("macro-box.nix defines checks");
    let defined: std::collections::BTreeSet<&str> = checks
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("macro-box"))
        .filter_map(|rest| rest.split_once(" ="))
        .filter(|(name, _)| name.is_empty() || name.starts_with('-'))
        .map(|(name, _)| name)
        .collect();
    let defined: std::collections::BTreeSet<String> = defined
        .iter()
        .map(|name| format!("macro-box{name}"))
        .collect();
    let run: std::collections::BTreeSet<String> = super::CHECKS
        .iter()
        .map(|check| (*check).to_owned())
        .collect();
    assert_eq!(run, defined);
}
