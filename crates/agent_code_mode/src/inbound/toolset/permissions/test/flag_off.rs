//! With agent permissions off, `DescribeCodeTools` serves exactly what main
//! served: the SDK overview, the discovery instructions and the hand-written
//! guide topics. (The tools' descriptions and schemas, and the prompt, are
//! pinned by the hosts' flag-off snapshots; the search topic and the indexes
//! are generated from the SDK and change with it.) The snapshot was taken
//! from main's code before the language docs existed; regenerate it only for
//! a change meant to reach flag-off agents, with `UPDATE_FLAG_OFF_SNAPSHOT=1`.

use crate::inbound::toolset::{CodeGuideTopic, CodeHost, DescribeCodeTools};
use macro_user_id::user_id::MacroUserIdStr;
use tokio_util::sync::CancellationToken;

const SNAPSHOT: &str = "src/inbound/toolset/permissions/test/flag_off_docs.json";

#[tokio::test]
async fn flag_off_discovery_serves_what_main_served() {
    let user = MacroUserIdStr::parse_from_str("macro|fixture@example.com").unwrap();
    let described = DescribeCodeTools {
        task: None,
        names: Vec::new(),
        topics: vec![
            CodeGuideTopic::Ai,
            CodeGuideTopic::Templates,
            CodeGuideTopic::Examples,
        ],
    }
    .describe(CodeHost::Session, &user, None, &CancellationToken::new())
    .await
    .unwrap();
    let actual = serde_json::json!({
        "sdk_guide": described.sdk_guide,
        "instructions": described.instructions,
        "guides": described.guides,
    });
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(SNAPSHOT);
    let rendered = format!("{}\n", serde_json::to_string_pretty(&actual).unwrap());
    if std::env::var_os("UPDATE_FLAG_OFF_SNAPSHOT").is_some() {
        std::fs::write(&path, rendered).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap();
    assert!(
        expected == rendered,
        "flag-off DescribeCodeTools serves something other than main did; diff {SNAPSHOT} against UPDATE_FLAG_OFF_SNAPSHOT=1 output"
    );
}
