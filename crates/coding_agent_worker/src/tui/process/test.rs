use super::*;

/// `ps` run by macrod (600) lists itself (700) among macrod's children.
const TABLE: &str = "\
    1     0 /sbin/launchd
  400     1 /usr/sbin/sshd
  500   400 /opt/homebrew/bin/fish
  600   500 /Users/eric/.cargo/bin/macrod
  601   600 /usr/local/bin/claude
  602   600 pbcopy
  700   600 ps
";

#[test]
fn children_reads_only_the_direct_children() {
    assert_eq!(
        children(TABLE, 600, 700),
        vec![(601, "claude".to_owned()), (602, "pbcopy".to_owned())]
    );
}

#[test]
fn pick_finds_the_child_named_like_the_command() {
    let found = pick(children(TABLE, 600, 700), "/usr/local/bin/claude");
    assert_eq!(found, Some((601, "claude".to_owned())));
}

#[test]
fn a_harness_running_under_another_name_is_found_beside_the_ps_that_listed_it() {
    // An agent installed as a script runs as its interpreter.
    let table = "\
  600   500 /Users/me/.local/bin/macrod
  601   600 /opt/homebrew/bin/python3.11
  700   600 ps
";
    let found = pick(children(table, 600, 700), "hermes");
    assert_eq!(found, Some((601, "python3.11".to_owned())));
}

#[test]
fn pick_takes_a_lone_child_whatever_its_name() {
    let found = pick(vec![(900, "node".to_owned())], "npx");
    assert_eq!(found, Some((900, "node".to_owned())));
}

#[test]
fn pick_names_nothing_when_ambiguous() {
    let ambiguous = vec![(900, "node".to_owned()), (901, "pbcopy".to_owned())];
    assert_eq!(pick(ambiguous, "npx"), None);
}

#[cfg(unix)]
#[test]
fn own_children_lists_a_child_and_leaves_out_the_ps_that_listed_them() {
    let mut sleeper = std::process::Command::new("sleep")
        .arg("30")
        .spawn()
        .expect("spawn sleep");
    let listed = own_children();
    sleeper.kill().expect("stop sleep");
    sleeper.wait().expect("reap sleep");

    let listed = listed.expect("ps lists this process's children");
    assert!(
        listed.contains(&(sleeper.id(), "sleep".to_owned())),
        "{listed:?}"
    );
    assert!(!listed.iter().any(|(_, name)| name == "ps"), "{listed:?}");
}
