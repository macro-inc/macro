use super::*;

#[expect(
    clippy::disallowed_methods,
    reason = "tests point at the Redis the developer runs, as label_write_sim does"
)]
fn client() -> RedisClient {
    let url = std::env::var("REDIS_URI").unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string());
    RedisClient::new(redis::Client::open(url).unwrap(), 60)
}

const WINDOW: Duration = Duration::from_secs(60);

#[tokio::test]
async fn one_look_per_window_queues_a_read_however_many_look() {
    let redis = client();
    let mailbox = Uuid::now_v7();

    assert!(
        redis
            .reserve_label_catalog_look(mailbox, WINDOW)
            .await
            .unwrap()
    );
    assert!(
        !redis
            .reserve_label_catalog_look(mailbox, WINDOW)
            .await
            .unwrap()
    );
    assert!(
        redis
            .reserve_label_catalog_look(Uuid::now_v7(), WINDOW)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_look_asks_nothing_while_the_catalog_was_read_within_its_window() {
    let redis = client();
    let mailbox = Uuid::now_v7();

    assert!(
        redis
            .claim_label_catalog_refresh(mailbox, WINDOW)
            .await
            .unwrap()
    );

    assert!(
        !redis
            .reserve_label_catalog_look(mailbox, WINDOW)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_look_given_back_lets_the_next_look_ask_again() {
    let redis = client();
    let mailbox = Uuid::now_v7();
    assert!(
        redis
            .reserve_label_catalog_look(mailbox, WINDOW)
            .await
            .unwrap()
    );

    redis.release_label_catalog_look(mailbox).await.unwrap();

    assert!(
        redis
            .reserve_label_catalog_look(mailbox, WINDOW)
            .await
            .unwrap()
    );
}
