use super::*;

const DOPPLER_PROJECTS: &str = include_str!("../../../../infra/stacks/doppler-projects/index.ts");
const INTERNAL_PKI: &str =
    include_str!("../../../../infra/stacks/internal-pki/doppler-projects.ts");

#[test]
fn the_platform_stacks_make_everything_the_service_reads() {
    assert_eq!(
        bootstrap("code-execution-service", DOPPLER_PROJECTS, INTERNAL_PKI),
        Bootstrap::Declared
    );
}

#[test]
fn a_project_no_stack_declares_is_missing() {
    let Bootstrap::Missing(reason) = bootstrap("no-such-service", DOPPLER_PROJECTS, INTERNAL_PKI)
    else {
        panic!("an undeclared project can't be bootstrapped");
    };
    assert!(reason.contains("doppler-projects"), "{reason}");
}

#[test]
fn a_project_without_a_certificate_is_missing() {
    let Bootstrap::Missing(reason) =
        bootstrap("code-execution-service", DOPPLER_PROJECTS, "export {}")
    else {
        panic!("a service with no certificate can't start");
    };
    assert!(reason.contains("internal-pki"), "{reason}");
}
