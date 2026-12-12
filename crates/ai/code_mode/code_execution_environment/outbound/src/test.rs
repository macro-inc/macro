use super::*;

/// An in-process placement whose Deno isn't there fails to connect: a host
/// never starts with an environment that can't run anything.
#[tokio::test]
async fn an_in_process_placement_without_deno_does_not_connect() {
    let scratch = std::env::temp_dir();
    let placement = Placement::InProcess(InProcessSettings {
        deno: scratch.join("no-such-deno"),
        scratch,
        heap_mb: 128,
    });
    assert!(connect(placement).await.is_err());
}
