use macro_user_id::cowlike::CowLike;
use wiremock::matchers::{body_json, header, method, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid")
        .unwrap()
        .into_owned()
}

async fn wakes(server: &MockServer) -> ComputerWakes {
    ComputerWakes::new(ComputerWakeClient::with_base_url(&server.uri(), "internal-key").unwrap())
}

/// A hibernated teammate's computer is woken for its mail: the harness is
/// asked to wake the agent's own computer, for mail, with the internal key.
#[tokio::test]
async fn mail_asks_the_harness_to_wake_the_agents_hibernated_computer() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        // The agent's id is one path segment, however its `|` and `@` are encoded.
        .and(path_regex(
            r"^/internal/computers/agents/macro(%7C|\|)ada(@|%40)agents\.macro\.invalid/wake$",
        ))
        .and(header("x-internal-auth-key", "internal-key"))
        .and(body_json(serde_json::json!({"cause": "mail_received"})))
        .respond_with(
            ResponseTemplate::new(202).set_body_json(serde_json::json!({"outcome": "woken"})),
        )
        .expect(1)
        .mount(&server)
        .await;

    wakes(&server).await.wake(&ada()).await.unwrap();
}

#[tokio::test]
async fn a_computer_waiting_for_room_or_none_at_all_is_done_but_a_failed_route_is_retried() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(202).set_body_json(serde_json::json!({"outcome": "waiting"})),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(202)
                .set_body_json(serde_json::json!({"outcome": "not_a_computer"})),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    let wakes = wakes(&server).await;

    let waiting = wakes.wake(&ada()).await;
    let no_computer = wakes.wake(&ada()).await;
    let failed = wakes.wake(&ada()).await;

    assert!(waiting.is_ok());
    assert!(no_computer.is_ok());
    assert!(failed.is_err(), "the relay defers it and asks again");
}
