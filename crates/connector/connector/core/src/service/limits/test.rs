use super::*;

fn limit(burst: u32, per_sec: u32) -> Buckets {
    Buckets::new(RateLimit { burst, per_sec })
}

#[test]
fn a_bucket_allows_its_burst_then_refills_at_its_rate() {
    let b = limit(3, 1);
    for _ in 0..3 {
        assert_eq!(b.take("k", 100), Ok(()));
    }
    assert_eq!(
        b.take("k", 100),
        Err(Error::RateLimited {
            retry_after_secs: 1
        })
    );
    assert_eq!(b.take("k", 101), Ok(()), "one more a second later");
    assert!(b.take("k", 101).is_err());
    assert_eq!(b.take("k", 104), Ok(()));
    assert_eq!(b.take("k", 104), Ok(()));
    assert_eq!(b.take("k", 104), Ok(()), "refilled to the burst, no more");
    assert!(b.take("k", 104).is_err());
}

#[test]
fn a_slow_rate_says_how_long_to_wait() {
    let b = limit(1, 1);
    assert_eq!(b.take("k", 0), Ok(()));
    assert_eq!(
        b.take("k", 0),
        Err(Error::RateLimited {
            retry_after_secs: 1
        })
    );
}

#[test]
fn keys_have_their_own_buckets_and_zero_turns_it_off() {
    let b = limit(1, 1);
    assert_eq!(b.take("a", 0), Ok(()));
    assert!(b.take("a", 0).is_err());
    assert_eq!(b.take("b", 0), Ok(()));
    let off = limit(0, 0);
    for _ in 0..1_000 {
        assert_eq!(off.take("k", 0), Ok(()));
    }
}

#[test]
fn a_refused_connection_costs_the_user_nothing() {
    let l = Limiter::new(RateLimits {
        per_user: RateLimit {
            burst: 2,
            per_sec: 1,
        },
        per_connection: RateLimit {
            burst: 1,
            per_sec: 1,
        },
    });
    assert_eq!(l.take("ada", "c1", 0), Ok(()));
    assert!(l.take("ada", "c1", 0).is_err(), "c1's bucket is empty");
    assert_eq!(l.take("ada", "c2", 0), Ok(()), "the user still had one");
    assert!(l.take("ada", "c3", 0).is_err(), "now the user's is empty");
}

#[test]
fn idle_full_buckets_are_dropped_past_the_cap() {
    let b = limit(1, 1);
    for i in 0..MAX_BUCKETS {
        assert_eq!(b.take(&i.to_string(), 0), Ok(()));
    }
    assert_eq!(b.take("late", 10), Ok(()));
    let kept = b.buckets.lock().unwrap().len();
    assert_eq!(kept, 1, "every idle bucket was full again and dropped");
}
