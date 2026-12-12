use super::*;

/// `ps` run by macrod (600) lists itself (700) among macrod's children.
const TABLE: &str = "\
    1     0 Ss   /sbin/launchd
  400     1 Ss   /usr/sbin/sshd
  500   400 S    /opt/homebrew/bin/fish
  600   500 S+   /Users/eric/.cargo/bin/macrod
  601   600 S+   /usr/local/bin/claude
  602   600 S    pbcopy
  700   600 R+   ps
";

/// macrod (600) has a harness (601), a browser helper still running (650),
/// which is another macrod, and the `ps` that listed them (700).
fn beside_a_running_helper(harness: &str) -> String {
    format!(
        "\
  600   500 S+   /Users/me/.local/bin/macrod
  601   600 S+   {harness}
  650   600 S+   /Users/me/.local/bin/macrod
  700   600 R+   ps
"
    )
}

#[test]
fn children_reads_only_the_direct_children() {
    assert_eq!(
        children(TABLE, 600, &[700]),
        vec![(601, "claude".to_owned()), (602, "pbcopy".to_owned())]
    );
}

#[test]
fn pick_finds_the_child_named_like_the_command() {
    let found = pick(children(TABLE, 600, &[700]), "/usr/local/bin/claude");
    assert_eq!(found, Some((601, "claude".to_owned())));
}

#[test]
fn a_harness_running_under_another_name_is_found_beside_the_ps_that_listed_it() {
    // An agent installed as a script runs as its interpreter.
    let table = "\
  600   500 S+   /Users/me/.local/bin/macrod
  601   600 S+   /opt/homebrew/bin/python3.11
  700   600 R+   ps
";
    let found = pick(children(table, 600, &[700]), "hermes");
    assert_eq!(found, Some((601, "python3.11".to_owned())));
}

#[test]
fn a_harness_running_under_another_name_is_found_beside_an_exited_child() {
    // A child that has exited but is not yet reaped.
    let table = "\
  600   500 S+   /Users/me/.local/bin/macrod
  601   600 S+   /opt/homebrew/bin/python3.11
  650   600 Z+   (pbcopy)
  700   600 R+   ps
";
    let found = pick(children(table, 600, &[700]), "hermes");
    assert_eq!(found, Some((601, "python3.11".to_owned())));
}

#[test]
fn a_harness_running_under_another_name_is_found_beside_a_running_helper() {
    let table = beside_a_running_helper("/opt/homebrew/bin/python3.11");
    let found = pick(children(&table, 600, &[650, 700]), "hermes");
    assert_eq!(found, Some((601, "python3.11".to_owned())));
}

#[test]
fn a_harness_that_is_this_program_is_found_beside_a_running_helper() {
    // A native herdr agent runs as `macrod herdr-acp`.
    let table = beside_a_running_helper("/Users/me/.local/bin/macrod");
    let found = pick(
        children(&table, 600, &[650, 700]),
        "/Users/me/.local/bin/macrod",
    );
    assert_eq!(found, Some((601, "macrod".to_owned())));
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

/// Held by each test that runs `ps`: tests run as threads of one process, so
/// one test's `ps` would otherwise be a live child in another's listing.
#[cfg(unix)]
static LISTING: Mutex<()> = Mutex::new(());

#[cfg(unix)]
#[test]
fn own_children_lists_a_child_and_leaves_out_the_ps_that_listed_them() {
    let _listing = LISTING.lock().unwrap_or_else(PoisonError::into_inner);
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

#[cfg(unix)]
#[test]
fn own_children_leaves_out_a_child_that_exited_unreaped() {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};

    let _listing = LISTING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut exited = std::process::Command::new("true")
        .spawn()
        .expect("spawn true");
    // Block until it has exited, leaving it unreaped (a zombie).
    waitid(
        WaitId::Pid(Pid::from_child(&exited)),
        WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
    )
    .expect("wait for true to exit");
    let listed = own_children();
    exited.wait().expect("reap true");

    let listed = listed.expect("ps lists this process's children");
    assert!(
        !listed.iter().any(|(pid, _)| *pid == exited.id()),
        "{listed:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_helper_is_left_out_while_it_runs_and_reaped_once_it_exits() {
    use rustix::process::{Pid, WaitOptions, waitpid};

    let _listing = LISTING.lock().unwrap_or_else(PoisonError::into_inner);
    // `cat` runs until its input closes.
    let mut helper = std::process::Command::new("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("spawn cat");
    let input = helper.stdin.take().expect("cat's input");
    let pid = helper.id();
    let reaper = track_helper(helper);

    let listed = own_children().expect("ps lists this process's children");
    assert!(!listed.iter().any(|(child, _)| *child == pid), "{listed:?}");

    drop(input);
    reaper.join().expect("reaper finishes");
    assert!(!helpers().contains(&pid));
    let pid = Pid::from_raw(pid.try_into().expect("pid fits")).expect("nonzero pid");
    assert!(
        waitpid(Some(pid), WaitOptions::NOHANG).is_err(),
        "the helper is reaped"
    );
}
