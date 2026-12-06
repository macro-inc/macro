use std::collections::BTreeSet;

use super::*;

#[test]
fn every_mode_builds_with_unique_names() {
    let modes = all();
    let names: BTreeSet<&str> = modes.iter().map(|m| m.name).collect();
    assert_eq!(names.len(), modes.len());
    for m in &modes {
        match (&m.def, &m.target) {
            (Some(def), ConnectTarget::Provider(id)) => {
                assert_eq!(def.id.0, m.name);
                assert_eq!(id, &def.id);
                assert_eq!(m.profile.name, m.name);
            }
            (None, ConnectTarget::McpServer(url)) => {
                assert_eq!(Some(m.profile.name.as_str()), url.host_str());
            }
            other => panic!("{}: definition and target disagree: {other:?}", m.name),
        }
    }
}
