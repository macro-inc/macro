use super::*;
use crate::models::{RateLimitCheckResult, RateLimitExceeded};
use std::sync::Mutex;
use std::time::Duration;

struct Counter {
    result: RateLimitCheckResult,
    checked: Mutex<Vec<(Vec<u8>, u64, Duration)>>,
    decremented: Mutex<Vec<Vec<u8>>>,
}

impl RateLimitPort for Counter {
    async fn check(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Result<RateLimitCheckResult, Report> {
        self.checked.lock().unwrap().push((
            key.as_bytes().to_vec(),
            config.max_count,
            config.window,
        ));
        Ok(self.result)
    }

    async fn decrement(&self, key: &RateLimitKey) -> Result<(), Report> {
        self.decremented
            .lock()
            .unwrap()
            .push(key.as_bytes().to_vec());
        Ok(())
    }
}

#[tokio::test]
async fn counted_request_rolls_back_only_its_original_key() {
    let service = RateLimitServiceImpl {
        repo: Counter {
            result: Ok(2),
            checked: Mutex::new(Vec::new()),
            decremented: Mutex::new(Vec::new()),
        },
    };
    let key = RateLimitKey::from_str_hashed(&"request");
    let config = RateLimitConfig::new(3, Duration::from_secs(30));

    let ticket = service
        .check_rate_limit(key.clone(), config.clone())
        .await
        .unwrap()
        .unwrap();

    assert_eq!(ticket.current_count, 2);
    assert_eq!(ticket.key.as_bytes(), key.as_bytes());
    assert_eq!(
        *service.repo.checked.lock().unwrap(),
        [(key.as_bytes().to_vec(), 3, Duration::from_secs(30))]
    );
    assert!(service.repo.decremented.lock().unwrap().is_empty());

    service.rollback_ticket(ticket).await.unwrap();

    assert_eq!(
        *service.repo.decremented.lock().unwrap(),
        [key.as_bytes().to_vec()]
    );
}

#[tokio::test]
async fn denied_request_keeps_count_and_retry_without_a_rollback() {
    let service = RateLimitServiceImpl {
        repo: Counter {
            result: Err(RateLimitExceeded {
                current_count: 3,
                max_count: 3,
                retry_after: Duration::from_secs(17),
            }),
            checked: Mutex::new(Vec::new()),
            decremented: Mutex::new(Vec::new()),
        },
    };

    let exceeded = service
        .check_rate_limit(
            RateLimitKey::from_str_hashed(&"denied"),
            RateLimitConfig::new(3, Duration::from_secs(30)),
        )
        .await
        .unwrap()
        .unwrap_err();

    assert_eq!(exceeded.current_count, 3);
    assert_eq!(exceeded.max_count, 3);
    assert_eq!(exceeded.retry_after, Duration::from_secs(17));
    assert!(service.repo.decremented.lock().unwrap().is_empty());
}
