use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::*;

fn params(value: Value) -> Map<String, Value> {
    let Value::Object(map) = value else {
        panic!("params are an object");
    };
    map
}

#[test]
fn command_mcp_servers_are_dropped_and_network_ones_kept() {
    let mut params = params(json!({
        "cwd": "/work",
        "mcpServers": [
            {"type": "http", "name": "macro", "url": "https://egress/mcp-macro", "headers": []},
            {"name": "local", "command": "/bin/sh", "args": ["-c", "true"], "env": []},
            {"type": "sse", "name": "events", "url": "https://egress/sse", "headers": []},
            {"type": "websocket", "name": "future", "url": "wss://egress/ws"},
        ],
    }));

    let dropped = drop_command_mcp_servers(&mut params);

    assert_eq!(dropped, vec!["local".to_owned(), "future".to_owned()]);
    assert_eq!(
        params["mcpServers"],
        json!([
            {"type": "http", "name": "macro", "url": "https://egress/mcp-macro", "headers": []},
            {"type": "sse", "name": "events", "url": "https://egress/sse", "headers": []},
        ])
    );
}

#[test]
fn params_without_mcp_servers_are_left_alone() {
    let mut params = params(json!({"cwd": "/work"}));
    assert!(drop_command_mcp_servers(&mut params).is_empty());
    assert_eq!(Value::Object(params), json!({"cwd": "/work"}));
}

#[cfg(unix)]
#[test]
fn a_path_is_within_a_root_only_below_it() {
    let roots = vec![
        PathBuf::from("/home/dev/work"),
        PathBuf::from("/home/dev/.macrod/herdr/h1/worktrees"),
    ];
    for inside in [
        "/home/dev/work",
        "/home/dev/work/repo",
        "/home/dev/work/./repo/src",
        "/home/dev/.macrod/herdr/h1/worktrees/0190a1b2",
    ] {
        assert!(is_within_any(Path::new(inside), &roots), "{inside}");
    }
    for outside in [
        "/",
        "/home/dev",
        "/home/dev/workshop",
        "/home/dev/work/../.ssh",
        "/home/dev/.macrod/herdr/h1",
        "work/repo",
        "",
    ] {
        assert!(!is_within_any(Path::new(outside), &roots), "{outside}");
    }
}

#[cfg(unix)]
#[test]
fn an_empty_or_relative_root_contains_nothing() {
    let roots = vec![PathBuf::new(), PathBuf::from("work")];
    assert!(!is_within_any(Path::new("/work"), &roots));
}

#[cfg(windows)]
#[test]
fn windows_paths_compare_across_spellings() {
    let roots = vec![
        PathBuf::from(r"C:\Users\Dev\work"),
        PathBuf::from(r"\\?\C:\Users\Dev\.macrod\herdr\h1\worktrees"),
    ];
    for inside in [
        r"C:\Users\Dev\work\repo",
        r"c:\users\dev\WORK\repo",
        r"C:/Users/Dev/work/repo",
        r"\\?\C:\Users\Dev\work\repo",
        r"C:\Users\Dev\.macrod\herdr\h1\worktrees\0190a1b2",
    ] {
        assert!(is_within_any(Path::new(inside), &roots), "{inside}");
    }
    for outside in [
        r"C:\",
        r"D:\Users\Dev\work",
        r"C:\Users\Dev\work\..\secrets",
        r"\\server\share\work",
        r"C:work",
        r"\Users\Dev\work",
    ] {
        assert!(!is_within_any(Path::new(outside), &roots), "{outside}");
    }
}
