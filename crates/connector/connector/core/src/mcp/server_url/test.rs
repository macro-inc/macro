use super::*;

#[test]
fn pasted_urls_are_checked_and_canonical() {
    let url = canonical_server_url("https://MCP.Example.com/mcp/").unwrap();
    assert_eq!(url.as_str(), "https://mcp.example.com/mcp");
    for bad in [
        "http://mcp.example.com/mcp",
        "https://user:pw@mcp.example.com/",
        "https://user@mcp.example.com/",
        "https://mcp.example.com/#x",
        "https://mcp.example.com/mcp?k=v",
        "https://127.0.0.1/mcp",
        "https://0x7f.1/mcp",
        "https://[::1]/mcp",
        "https://169.254.169.254/latest",
        "https://localhost/mcp",
        "https://localhost./mcp",
        "https://metadata.internal/",
        "https://printer.local/mcp",
        "https://app.localhost/mcp",
        "mcp.example.com",
        "",
    ] {
        assert!(
            matches!(canonical_server_url(bad), Err(Error::Invalid(_))),
            "{bad}"
        );
    }
}

#[test]
fn the_provider_id_and_the_url_agree() {
    let url = canonical_server_url("https://mcp.example.com/mcp").unwrap();
    let id = mcp_provider_id(&url);
    assert_eq!(id.0, "mcp:mcp.example.com/mcp");
    assert_eq!(server_url_of(&id).unwrap().unwrap(), url);

    let root = canonical_server_url("https://mcp.example.com/").unwrap();
    assert_eq!(mcp_provider_id(&root).0, "mcp:mcp.example.com");
    assert_eq!(text(&root), "https://mcp.example.com");

    assert!(server_url_of(&ProviderId("notion".into())).is_none());
    for odd in [
        "mcp:MCP.example.com/mcp",
        "mcp:mcp.example.com/mcp/",
        "mcp:localhost",
    ] {
        assert!(
            matches!(
                server_url_of(&ProviderId(odd.into())),
                Some(Err(Error::Invalid(_)))
            ),
            "{odd}"
        );
    }
}

#[test]
fn a_pasted_url_may_be_up_to_2048_bytes() {
    let base = "https://mcp.example.com/";
    let of_len = |n: usize| format!("{base}{}", "a".repeat(n - base.len()));
    assert!(canonical_server_url(&of_len(MAX_URL_LEN)).is_ok());
    for n in [MAX_URL_LEN + 1, MAX_URL_LEN + 100] {
        assert!(
            matches!(canonical_server_url(&of_len(n)), Err(Error::Invalid(_))),
            "{n}"
        );
    }
}

#[test]
fn the_refusal_says_whether_the_host_is_private_or_an_address() {
    let why = |s: &str| match canonical_server_url(s) {
        Err(Error::Invalid(m)) => m,
        other => panic!("{s}: {other:?}"),
    };
    assert!(why("https://printer.local/mcp").contains("public host"));
    assert!(why("https://127.0.0.1/mcp").contains("not an IP address"));
}

#[test]
fn only_the_slash_of_an_empty_path_is_dropped_from_the_text() {
    for kept in [
        "https://mcp.example.com/a/",
        "https://mcp.example.com/?next=/",
        "https://mcp.example.com/#/",
    ] {
        assert_eq!(text(&Url::parse(kept).unwrap()), kept);
    }
    assert_eq!(
        text(&Url::parse("https://mcp.example.com").unwrap()),
        "https://mcp.example.com"
    );
}
