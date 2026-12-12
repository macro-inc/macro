use super::{Exporter, tracer_provider};

#[test]
fn protocol_selects_the_exporter() {
    let endpoint = || "http://collector:4317".to_owned();
    assert_eq!(
        Exporter::parse(endpoint(), None),
        Some(Exporter::Grpc(endpoint()))
    );
    assert_eq!(
        Exporter::parse(endpoint(), Some("grpc")),
        Some(Exporter::Grpc(endpoint()))
    );
    assert_eq!(
        Exporter::parse(endpoint(), Some("http/protobuf")),
        Some(Exporter::Http {
            endpoint: endpoint(),
            computer: None,
        })
    );
}

#[test]
fn another_tools_protocol_turns_telemetry_off_instead_of_panicking() {
    assert_eq!(
        Exporter::from_values(Some("http://collector:4318".to_owned()), Some("http/json")),
        None
    );
    assert_eq!(Exporter::from_values(None, Some("http/json")), None);
}

#[tokio::test]
async fn an_unbuildable_exporter_runs_without_telemetry() {
    assert!(tracer_provider(Exporter::Grpc("not a url".to_owned()), None).is_none());
}
