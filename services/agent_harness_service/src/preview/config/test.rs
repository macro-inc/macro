use super::*;

#[test]
fn preview_deployment_reads_its_configured_spelling() {
    assert_eq!(
        serde_json::from_str::<PreviewDeployment>("\"local_stack\"").unwrap(),
        PreviewDeployment::LocalStack
    );
    assert_eq!(
        serde_json::from_str::<PreviewDeployment>("\"gateway\"").unwrap(),
        PreviewDeployment::Gateway
    );
}
