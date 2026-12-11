use std::collections::BTreeMap;
use std::sync::Mutex;

use chrono::TimeDelta;

use super::*;

/// The Redis counter's model: one-minute buckets, windows of whole minutes
/// ending at the current one, buckets past the hour dropped.
#[derive(Default)]
struct MinuteBuckets {
    counts: Mutex<BTreeMap<i64, u64>>,
}

impl NewAddressCounter for MinuteBuckets {
    async fn count_new_address(&self, at: DateTime<Utc>) -> anyhow::Result<NewAddressCounts> {
        let now = at.timestamp().div_euclid(60);
        let mut counts = self.counts.lock().unwrap();
        *counts.entry(now).or_default() += 1;
        counts.retain(|minute, _| now - minute < 60);
        let within = |minutes: i64| {
            counts
                .iter()
                .filter(|(minute, _)| now - *minute < minutes)
                .map(|(_, count)| count)
                .sum()
        };
        Ok(NewAddressCounts {
            last_five_minutes: within(5),
            last_hour: within(60),
        })
    }
}

struct BrokenCounter;

impl NewAddressCounter for BrokenCounter {
    async fn count_new_address(&self, _at: DateTime<Utc>) -> anyhow::Result<NewAddressCounts> {
        anyhow::bail!("redis unreachable")
    }
}

fn start() -> DateTime<Utc> {
    "2027-01-15T08:00:00Z".parse().unwrap()
}

fn minutes(n: i64) -> TimeDelta {
    TimeDelta::minutes(n)
}

/// Asks for one new address at each instant, in order.
async fn admit_all(counter: &MinuteBuckets, at: &[DateTime<Utc>]) -> Vec<Admission> {
    let mut admissions = Vec::with_capacity(at.len());
    for at in at {
        admissions.push(admit_new_address(counter, *at).await);
    }
    admissions
}

fn admitted(admissions: &[Admission]) -> usize {
    admissions.iter().filter(|a| !a.is_refused()).count()
}

#[tokio::test]
async fn the_eleventh_new_address_in_five_minutes_is_refused() {
    let counter = MinuteBuckets::default();
    let at = [start(); 11];

    let admissions = admit_all(&counter, &at).await;

    assert_eq!(&admissions[..10], &[Admission::Admitted; 10]);
    assert_eq!(
        admissions[10],
        Admission::Refused(CeilingWindow::FiveMinutes)
    );
}

#[tokio::test]
async fn the_thirty_sixth_new_address_in_an_hour_is_refused() {
    let counter = MinuteBuckets::default();
    // One a minute stays far under the five-minute ceiling.
    let mut at: Vec<_> = (0..35).map(|i| start() + minutes(i)).collect();
    at.push(start() + minutes(59));

    let admissions = admit_all(&counter, &at).await;

    assert_eq!(&admissions[..35], &[Admission::Admitted; 35]);
    assert_eq!(admissions[35], Admission::Refused(CeilingWindow::Hour));
}

#[tokio::test]
async fn a_counter_that_fails_admits() {
    assert_eq!(
        admit_new_address(&BrokenCounter, start()).await,
        Admission::Uncounted
    );
    assert!(!Admission::Uncounted.is_refused());
}

/// 25 new addresses in five minutes, five a minute. The count is one for the
/// whole service, so it makes no difference that each came from a different
/// client address: the ceiling never sees one.
#[tokio::test]
async fn a_burst_of_twenty_five_in_five_minutes_is_cut_off_at_ten() {
    let counter = MinuteBuckets::default();
    let at: Vec<_> = (0..25).map(|i| start() + minutes(i / 5)).collect();

    let admissions = admit_all(&counter, &at).await;

    assert_eq!(&admissions[..10], &[Admission::Admitted; 10]);
    assert!(
        admissions[10..]
            .iter()
            .all(|a| *a == Admission::Refused(CeilingWindow::FiveMinutes)),
        "{admissions:?}"
    );
}

#[tokio::test]
async fn the_ceiling_opens_once_a_burst_stops() {
    let counter = MinuteBuckets::default();
    let burst = admit_all(&counter, &[start(); 25]).await;
    assert_eq!(admitted(&burst), 10);

    // Refused requests count, so the window stays shut while they keep coming…
    assert!(
        admit_new_address(&counter, start() + minutes(4))
            .await
            .is_refused()
    );
    // …and five quiet minutes later it admits again.
    assert_eq!(
        admit_new_address(&counter, start() + minutes(9)).await,
        Admission::Admitted
    );
}

/// Busy normal sign-up traffic, all sign-up methods together, as if every one
/// were by email code: three median hours (10), a p99 hour (22), then the
/// busiest hour (27) opening with the busiest five minutes (8). No one is
/// refused.
#[tokio::test]
async fn the_busiest_normal_traffic_is_never_refused() {
    let counter = MinuteBuckets::default();
    let mut at = Vec::new();
    // Median hours: one every six minutes.
    for i in 0..30 {
        at.push(start() + minutes(i * 6));
    }
    // A p99 hour: 22, evenly spread.
    let p99_hour = start() + minutes(180);
    for i in 0..22 {
        at.push(p99_hour + minutes(i * 60 / 22));
    }
    // The busiest hour: 8 in its first five minutes, 19 in the rest.
    let busiest_hour = start() + minutes(240);
    for minute in [0, 0, 1, 1, 2, 2, 3, 4] {
        at.push(busiest_hour + minutes(minute));
    }
    for i in 0..19 {
        at.push(busiest_hour + minutes(5 + i * 55 / 19));
    }
    assert_eq!(at.len(), 30 + 22 + 27);

    let admissions = admit_all(&counter, &at).await;

    assert_eq!(admissions, vec![Admission::Admitted; at.len()]);
}

/// Four hours of bursts and trickle, 174 new addresses: at most 25 in a five
/// minute window, ten windows of five or more. Counts per five-minute window,
/// in order.
const BURST_WINDOWS: [u32; 48] = [
    0, 0, 2, 12, 10, 4, 7, 2, 2, 20, 2, 2, 1, 1, 0, 1, 1, 2, 2, 1, 25, 0, 0, 6, 1, 18, 1, 1, 0, 0,
    1, 0, 1, 2, 8, 3, 0, 5, 0, 0, 1, 15, 1, 0, 2, 4, 4, 3,
];

#[tokio::test]
async fn four_hours_of_bursts_are_mostly_refused() {
    let counter = MinuteBuckets::default();
    let mut at = Vec::new();
    for (window, count) in (0_i64..).zip(BURST_WINDOWS) {
        let count = i64::from(count);
        for j in 0..count {
            at.push(start() + minutes(window * 5 + j * 5 / count));
        }
    }
    assert_eq!(at.len(), 174);
    assert_eq!(
        BURST_WINDOWS.iter().filter(|count| **count >= 5).count(),
        10
    );

    let admissions = admit_all(&counter, &at).await;

    assert_eq!(admitted(&admissions), 57);
    // No trailing hour ever admits more than the hour's ceiling.
    for (i, end) in at.iter().enumerate() {
        let in_hour = at[..=i]
            .iter()
            .zip(&admissions)
            .filter(|(t, a)| *end - **t < minutes(60) && !a.is_refused())
            .count();
        assert!(
            u64::try_from(in_hour).unwrap() <= HOUR_CEILING,
            "{in_hour} admitted by {end}"
        );
    }
}
