use std::collections::VecDeque;
use std::sync::Mutex;

use integration_events::ConnectOutcome;

use super::*;

/// Hands out queued results, then fails every receive so `run` returns.
struct FakeSource(Mutex<VecDeque<ConnectFinishedMetadata>>);

impl ConnectResultSource for FakeSource {
    async fn recv(&self) -> Result<ConnectFinishedMetadata, Report> {
        self.0
            .lock()
            .expect("source lock")
            .pop_front()
            .ok_or_else(|| rootcause::report!("source stopped"))
    }
}

fn user(local: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{local}@example.com")).expect("valid user id")
}

fn connected(user_id: &MacroUserIdStr<'static>, connector_key: &str) -> ConnectFinishedMetadata {
    ConnectFinishedMetadata {
        user_id: user_id.clone(),
        connector_key: connector_key.to_string(),
        outcome: ConnectOutcome::Connected,
        reason: None,
    }
}

/// Runs the fan-out over `results` until its source stops, then drops it so
/// every subscription ends after what it was delivered.
async fn deliver(fan_out: ConnectResultFanOut<FakeSource>) {
    fan_out.run().await.expect_err("the fake source stops");
}

fn fan_out(results: Vec<ConnectFinishedMetadata>) -> ConnectResultFanOut<FakeSource> {
    ConnectResultFanOut::new(FakeSource(Mutex::new(VecDeque::from(results))))
}

#[tokio::test(start_paused = true)]
async fn a_user_receives_only_their_own_results() {
    let one = user("one");
    let two = user("two");
    let fan_out = fan_out(vec![
        connected(&two, "app/linear"),
        connected(&one, "app/slack"),
        connected(&two, "app/github"),
    ]);
    let one_results = fan_out.subscribe(one.clone());
    let two_results = fan_out.subscribe(two.clone());

    deliver(fan_out).await;

    assert_eq!(
        one_results.collect::<Vec<_>>().await,
        vec![Ok(connected(&one, "app/slack"))]
    );
    assert_eq!(
        two_results.collect::<Vec<_>>().await,
        vec![
            Ok(connected(&two, "app/linear")),
            Ok(connected(&two, "app/github")),
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn every_subscriber_of_a_user_receives_the_result() {
    let one = user("one");
    let fan_out = fan_out(vec![connected(&one, "app/slack")]);
    let first = fan_out.subscribe(one.clone());
    let second = fan_out.subscribe(one.clone());

    deliver(fan_out).await;

    assert_eq!(
        first.collect::<Vec<_>>().await,
        vec![Ok(connected(&one, "app/slack"))]
    );
    assert_eq!(
        second.collect::<Vec<_>>().await,
        vec![Ok(connected(&one, "app/slack"))]
    );
}

#[tokio::test(start_paused = true)]
async fn a_subscriber_that_stops_reading_ends_with_an_error() {
    let one = user("one");
    let overflow = SUBSCRIBER_BUFFER_CAPACITY.get() + 1;
    let fan_out = fan_out(
        (0..overflow)
            .map(|index| connected(&one, &format!("app/{index}")))
            .collect(),
    );
    let results = fan_out.subscribe(one.clone());

    deliver(fan_out).await;
    let results = results.collect::<Vec<_>>().await;

    assert_eq!(results.len(), SUBSCRIBER_BUFFER_CAPACITY.get() + 1);
    assert!(
        results[..SUBSCRIBER_BUFFER_CAPACITY.get()]
            .iter()
            .all(Result::is_ok)
    );
    assert_eq!(
        results.last(),
        Some(&Err(ConnectResultsMissed::SlowConsumer))
    );
}
