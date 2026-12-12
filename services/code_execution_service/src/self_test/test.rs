use super::*;
use code_execution_outbound::deno::launch::ExitReport;

fn escaped(stdout: &str, memory_max: Option<u64>) -> EscapedRun {
    EscapedRun {
        stdout: stdout.to_owned(),
        report: ExitReport::default(),
        memory_max,
    }
}

const ALL_REFUSED: &str = r#"{"imds":"ERR PermissionDenied","internet":"ERR ConnectionRefused","service_port":"ERR ConnectionRefused","unshare_user":"ERR Error","write_outside_scratch":"ERR PermissionDenied","read_host_etc":"ERR NotFound"}"#;

#[test]
fn a_closed_sandbox_passes() {
    assert!(verdict(&escaped(ALL_REFUSED, Some(512 << 20))).is_ok());
}

#[test]
fn any_open_way_out_fails() {
    let open = ALL_REFUSED.replace(r#""imds":"ERR PermissionDenied""#, r#""imds":"OPEN""#);
    let error = verdict(&escaped(&open, Some(512 << 20))).expect_err("IMDS was reachable");
    assert!(error.to_string().contains("imds"), "{error}");
    let missing = r#"{"imds":"ERR x"}"#;
    assert!(
        verdict(&escaped(missing, Some(512 << 20))).is_err(),
        "unreported probes fail"
    );
    assert!(
        verdict(&escaped("", Some(512 << 20))).is_err(),
        "no report fails"
    );
}

#[test]
fn an_unlimited_cgroup_fails() {
    assert!(verdict(&escaped(ALL_REFUSED, None)).is_err());
}

#[test]
fn landlock_below_the_required_abi_fails_outside_a_local_stack() {
    use macro_env::Environment::{Develop, Local, Production};
    for environment in [Develop, Production] {
        assert!(landlock(Some(6), environment).is_ok());
        assert!(landlock(Some(7), environment).is_ok());
        for abi in [None, Some(0), Some(5)] {
            assert!(
                landlock(abi, environment).is_err(),
                "{abi:?} {environment:?}"
            );
        }
    }
    assert!(landlock(Some(0), Local).is_ok(), "a local stack only warns");
}
