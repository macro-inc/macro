use super::{BuildKind, command_through};

fn argv(cmd: &std::process::Command) -> Vec<String> {
    std::iter::once(cmd.get_program())
        .chain(cmd.get_args())
        .map(|part| part.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn without_a_wrapper_the_build_runs_directly() {
    let mut cmd = command_through(None, BuildKind::Cargo, "cargo");
    cmd.arg("build");
    assert_eq!(argv(&cmd), ["cargo", "build"]);
}

#[test]
fn a_wrapper_gets_the_kind_and_the_whole_command() {
    let mut cmd = command_through(Some("/opt/build-slot"), BuildKind::Nix, "nix");
    cmd.args(["build", ".#macro-box-docker"]);
    assert_eq!(
        argv(&cmd),
        [
            "/opt/build-slot",
            "nix",
            "--",
            "nix",
            "build",
            ".#macro-box-docker"
        ]
    );
}
