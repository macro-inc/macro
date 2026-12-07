use super::*;
use std::sync::LazyLock;

#[test]
fn a_user_has_one_open_stream_and_the_task_a_bounded_number() {
    static STREAMS: LazyLock<OpenStreams<&'static str>> = LazyLock::new(|| OpenStreams::new(2));

    let first = STREAMS.try_open("a").unwrap();
    assert_eq!(STREAMS.try_open("a").unwrap_err(), Refusal::AlreadyOpen);
    let second = STREAMS.try_open("b").unwrap();
    assert_eq!(STREAMS.try_open("c").unwrap_err(), Refusal::Full);
    // A user with a stream open is told so even when the task is full.
    assert_eq!(STREAMS.try_open("a").unwrap_err(), Refusal::AlreadyOpen);
    assert_eq!(STREAMS.len(), 2);

    // Closing a stream frees its user and its place.
    drop(first);
    let again = STREAMS.try_open("a").unwrap();
    drop(second);
    STREAMS.try_open("c").unwrap();
    drop(again);
}
