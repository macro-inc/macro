use super::*;

#[test]
fn an_index_cursor_survives_its_token() {
    let cursor = IndexCursor {
        at: "2026-12-02T09:30:00.123456Z".parse().unwrap(),
        message_id: ProviderMessageId("msg.with.dots-1".to_owned()),
    };

    let token = index_cursor_token(&cursor);

    assert_eq!(token, "1796203800123456.msg.with.dots-1");
    assert_eq!(parse_index_cursor(&token).unwrap(), cursor);
}

#[test]
fn a_cursor_the_index_never_made_is_refused() {
    for token in [
        "",
        "msg-1",
        "abc.msg-1",
        "1796203800123456.",
        "1796203800123456.../x",
    ] {
        assert!(parse_index_cursor(token).is_err(), "{token}");
    }
}
