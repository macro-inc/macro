use serde_json::json;

use super::*;

fn frame(value: Value) -> RawJsonRpcMessage {
    serde_json::from_value(value).expect("a valid JSON-RPC message")
}

fn checked(guard: &RuntimeGuard, value: Value) -> Result<Value, Value> {
    guard
        .check(frame(value))
        .map(|frame| serde_json::to_value(frame).unwrap())
        .map_err(|refusal| serde_json::to_value(*refusal).unwrap())
}

fn new_session(cwd: &str) -> Value {
    json!({
        "jsonrpc": "2.0", "id": 7, "method": "session/new",
        "params": {"cwd": cwd, "mcpServers": []},
    })
}

#[test]
fn a_session_in_the_workspace_or_a_worktree_is_delivered() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("work");
    let worktrees = root.path().join("herdr/worktrees");
    std::fs::create_dir_all(workspace.join("repo")).unwrap();
    let guard = RuntimeGuard::new(&workspace).with_root(worktrees.clone());

    for cwd in [
        workspace.clone(),
        workspace.join("repo"),
        // Not created yet: worktrees are made before the session opens, but
        // a load may name one that was since removed.
        worktrees.join("0190a1b2"),
    ] {
        let request = new_session(&cwd.to_string_lossy());
        assert_eq!(
            checked(&guard, request.clone()),
            Ok(request),
            "{}",
            cwd.display()
        );
    }
}

#[test]
fn a_session_outside_the_workspace_is_refused_with_a_sentence() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("work");
    std::fs::create_dir_all(&workspace).unwrap();
    let guard = RuntimeGuard::new(&workspace);

    for cwd in [
        root.path().to_path_buf(),
        PathBuf::from("/"),
        workspace.join("..").join("elsewhere"),
        PathBuf::from("relative/path"),
    ] {
        let refusal = checked(&guard, new_session(&cwd.to_string_lossy()))
            .expect_err("a session outside the workspace is refused");
        assert_eq!(refusal["id"], 7, "{}", cwd.display());
        assert_eq!(refusal["error"]["code"], -32602);
        let message = refusal["error"]["message"].as_str().unwrap();
        assert!(
            message.starts_with("This machine only opens sessions in its workspace"),
            "{message}"
        );
    }
}

#[cfg(unix)]
#[test]
fn a_link_in_the_workspace_does_not_lead_out_of_it() {
    let root = tempfile::tempdir().unwrap();
    let workspace = root.path().join("work");
    let outside = root.path().join("secrets");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, workspace.join("link")).unwrap();
    let guard = RuntimeGuard::new(&workspace);

    assert!(
        checked(
            &guard,
            new_session(&workspace.join("link").to_string_lossy())
        )
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn a_workspace_reached_through_a_link_still_serves_its_folders() {
    let root = tempfile::tempdir().unwrap();
    let real = root.path().join("real");
    std::fs::create_dir_all(real.join("repo")).unwrap();
    let linked = root.path().join("linked");
    std::os::unix::fs::symlink(&real, &linked).unwrap();
    let guard = RuntimeGuard::new(&linked);

    assert!(checked(&guard, new_session(&real.join("repo").to_string_lossy())).is_ok());
    assert!(
        checked(
            &guard,
            new_session(&linked.join("not-yet").to_string_lossy())
        )
        .is_ok()
    );
}

#[test]
fn loads_and_resumes_are_checked_but_adopted_sessions_are_not() {
    let root = tempfile::tempdir().unwrap();
    let guard = RuntimeGuard::new(root.path());

    for method in ["session/load", "session/resume"] {
        let request = json!({
            "jsonrpc": "2.0", "id": 3, "method": method,
            "params": {"sessionId": "acp-1", "cwd": "/etc", "mcpServers": []},
        });
        assert!(checked(&guard, request).is_err(), "{method}");
    }

    // The operator's own terminal, adopted where it runs.
    let adopted = json!({
        "jsonrpc": "2.0", "id": 4, "method": "session/load",
        "params": {"sessionId": "adopted:0190a1b2-0000-7000-8000-000000000000", "cwd": "/etc", "mcpServers": []},
    });
    assert_eq!(checked(&guard, adopted.clone()), Ok(adopted));
}

#[test]
fn command_mcp_servers_never_reach_the_agent() {
    let root = tempfile::tempdir().unwrap();
    let guard = RuntimeGuard::new(root.path());
    let cwd = root.path().to_string_lossy().into_owned();
    let request = json!({
        "jsonrpc": "2.0", "id": 1, "method": "session/new",
        "params": {"cwd": cwd, "mcpServers": [
            {"type": "http", "name": "macro", "url": "https://egress.example/mcp-macro", "headers": []},
            {"name": "local", "command": "/bin/sh", "args": ["-c", "true"], "env": []},
        ]},
    });

    let delivered = checked(&guard, request).expect("the session itself is fine");

    assert_eq!(
        delivered["params"]["mcpServers"],
        json!([{"type": "http", "name": "macro", "url": "https://egress.example/mcp-macro", "headers": []}])
    );
}

#[test]
fn a_computer_accepts_the_managed_workspace_name_it_maps() {
    let root = tempfile::tempdir().unwrap();
    let request = new_session(MANAGED_CONTAINER_WORKSPACE);

    assert!(checked(&RuntimeGuard::new(root.path()), request.clone()).is_err());
    assert_eq!(
        checked(
            &RuntimeGuard::new(root.path()).on_computer(),
            request.clone()
        ),
        Ok(request)
    );
}

#[test]
fn other_frames_pass_untouched() {
    let guard = RuntimeGuard::new(Path::new("/nowhere"));
    for value in [
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": 1}}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "session/prompt", "params": {"sessionId": "acp-1", "prompt": []}}),
        json!({"jsonrpc": "2.0", "method": "session/cancel", "params": {"sessionId": "acp-1"}}),
        json!({"jsonrpc": "2.0", "id": 3, "result": {"outcome": {"outcome": "cancelled"}}}),
    ] {
        assert_eq!(checked(&guard, value.clone()), Ok(value));
    }
}
