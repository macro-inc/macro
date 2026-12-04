use super::*;

/// The web bridge's copy of the requests the scopes count as reads, which
/// decides what needs a gesture; it must match the scopes' own list.
const WEB_POST_READS: &str =
    include_str!("../../../../../apps/web/src/features/block-artifact/bridge/post-reads.json");

#[test]
fn the_bridge_counts_the_same_post_reads_as_the_scopes() {
    let web: Vec<(String, String)> = serde_json::from_str(WEB_POST_READS).unwrap();
    let scopes = agent_correlation::scope::POST_READS
        .iter()
        .map(|(method, path)| ((*method).to_owned(), (*path).to_owned()))
        .collect::<Vec<_>>();
    assert_eq!(web, scopes);
}

#[test]
fn runtime_2_installs_the_sdk_over_the_frame() {
    let script = runtime_script(RuntimeVersion::V2);
    assert!(script.contains("macro:ready"));
    assert!(script.contains("macro:request"));
    assert!(script.contains(".sdk.invalid"));
    assert_ne!(script, runtime_script(RuntimeVersion::V1));
}

#[test]
fn the_frame_stamps_gestures_and_relays_answers() {
    assert!(FRAME_SCRIPT.contains("navigator.userActivation?.isActive === true"));
    assert!(FRAME_SCRIPT.contains("macro:frame:relay"));
}
