use super::CallbackRequest;

#[test]
fn callback_page_is_chosen_from_the_query() {
    for (state, code, error, expected) in [
        (Some("s"), Some("c"), None, CallbackRequest::Flow("s")),
        (
            Some("s"),
            None,
            Some("access_denied"),
            CallbackRequest::Flow("s"),
        ),
        (Some("s"), None, None, CallbackRequest::Flow("s")),
        (None, Some("c"), None, CallbackRequest::Installed),
        (None, Some(""), None, CallbackRequest::Expired),
        (
            None,
            Some("c"),
            Some("access_denied"),
            CallbackRequest::Expired,
        ),
        (None, None, Some("access_denied"), CallbackRequest::Expired),
        (None, None, None, CallbackRequest::Expired),
    ] {
        assert_eq!(
            CallbackRequest::classify(state, code, error),
            expected,
            "{state:?} {code:?} {error:?}"
        );
    }
}
