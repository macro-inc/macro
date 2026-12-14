use super::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use tracing::instrument::WithSubscriber;
use tracing_subscriber::{Layer, layer::SubscriberExt};

const LINK: Uuid = Uuid::from_u128(1);
const MESSAGE: Uuid = Uuid::from_u128(2);
const WRITE: Uuid = Uuid::from_u128(3);

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Read(Uuid, Uuid, bool),
    ReadBatch(Vec<Uuid>, Uuid, bool),
    StarredBatch(Vec<Uuid>, Uuid, bool),
}
#[derive(Default)]
struct Fake {
    calls: Vec<Call>,
    fail_at: Option<usize>,
    count: usize,
    read: Option<Uuid>,
}
impl Fake {
    fn record(&mut self, call: Call) -> anyhow::Result<()> {
        self.calls.push(call);
        if self.fail_at == Some(self.calls.len()) {
            anyhow::bail!("query failed");
        }
        Ok(())
    }
}
impl MessageFlagQueries for Fake {
    async fn read(
        &mut self,
        message: Uuid,
        link: Uuid,
        read: bool,
    ) -> anyhow::Result<Option<Uuid>> {
        self.record(Call::Read(message, link, read))?;
        Ok(self.read)
    }
    async fn read_batch(
        &mut self,
        messages: Vec<Uuid>,
        link: Uuid,
        read: bool,
    ) -> anyhow::Result<usize> {
        self.record(Call::ReadBatch(messages, link, read))?;
        Ok(self.count)
    }
    async fn starred_batch(
        &mut self,
        messages: Vec<Uuid>,
        link: Uuid,
        starred: bool,
    ) -> anyhow::Result<usize> {
        self.record(Call::StarredBatch(messages, link, starred))?;
        Ok(self.count)
    }
}

#[tokio::test]
async fn read_and_starred_counts_preserve_the_zero_count_difference() {
    // Under a subscriber: a warning callsite first reached with none caches
    // no interest and hides it from the warning test running alongside.
    async {
        for starred in [true, false] {
            let mut fake = Fake::default();
            let result = if starred {
                update_message_starred_status_batch(&mut fake, vec![], LINK, true).await
            } else {
                update_message_read_status_batch(&mut fake, vec![], LINK, true).await
            };
            assert_eq!(result.unwrap(), 0);
            assert!(fake.calls.is_empty());
            for count in [0, 1, 2] {
                let mut fake = Fake {
                    count,
                    ..Default::default()
                };
                let result = if starred {
                    update_message_starred_status_batch(&mut fake, vec![MESSAGE, WRITE], LINK, false)
                        .await
                } else {
                    update_message_read_status_batch(&mut fake, vec![MESSAGE, WRITE], LINK, false).await
                };
                if !starred && count == 0 {
                    assert_eq!(
                        result.unwrap_err().to_string(),
                        format!(
                            "no messages updated for link {LINK}: none of the 2 requested ids belong to it"
                        )
                    );
                } else {
                    assert_eq!(result.unwrap(), count);
                }
                assert_eq!(
                    fake.calls,
                    [if starred {
                        Call::StarredBatch(vec![MESSAGE, WRITE], LINK, false)
                    } else {
                        Call::ReadBatch(vec![MESSAGE, WRITE], LINK, false)
                    }]
                );
            }
            let mut fake = Fake {
                fail_at: Some(1),
                ..Default::default()
            };
            let result = if starred {
                update_message_starred_status_batch(&mut fake, vec![MESSAGE], LINK, true).await
            } else {
                update_message_read_status_batch(&mut fake, vec![MESSAGE], LINK, true).await
            };
            assert_eq!(result.unwrap_err().to_string(), "query failed");
        }
        for read in [None, Some(MESSAGE)] {
            let mut fake = Fake {
                read,
                ..Default::default()
            };
            assert_eq!(
                update_message_read_status(&mut fake, MESSAGE, LINK, false)
                    .await
                    .unwrap(),
                read
            );
            assert_eq!(fake.calls, [Call::Read(MESSAGE, LINK, false)]);
        }
        let mut fake = Fake {
            fail_at: Some(1),
            ..Default::default()
        };
        assert_eq!(
            update_message_read_status(&mut fake, MESSAGE, LINK, true)
                .await
                .unwrap_err()
                .to_string(),
            "query failed"
        );
    }
    .with_subscriber(tracing_subscriber::registry().with(Capture::default()))
    .await;
}

type Event = (String, BTreeMap<String, String>);

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<Event>>>);
#[derive(Default)]
struct Fields(BTreeMap<String, String>);
impl tracing::field::Visit for Fields {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name().into(), format!("{value:?}"));
    }
}
impl<S: tracing::Subscriber> Layer<S> for Capture {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        let mut fields = Fields::default();
        event.record(&mut fields);
        self.0
            .lock()
            .unwrap()
            .push((event.metadata().level().to_string(), fields.0));
    }
}

#[tokio::test]
async fn read_and_starred_warnings_keep_their_exact_fields() {
    for single in [true, false] {
        let mut fake = Fake {
            count: 1,
            ..Default::default()
        };
        let capture = Capture::default();
        async {
            if single {
                update_message_read_status(&mut fake, MESSAGE, LINK, true)
                    .await
                    .unwrap();
            } else {
                update_message_read_status_batch(&mut fake, vec![MESSAGE, WRITE], LINK, false)
                    .await
                    .unwrap();
            }
        }
        .with_subscriber(tracing_subscriber::registry().with(capture.clone()))
        .await;
        let fields = if single {
            BTreeMap::from([
                (
                    "message".into(),
                    "No message was updated - message may not exist or doesn't belong to the inbox"
                        .into(),
                ),
                ("message_id".into(), MESSAGE.to_string()),
                ("link_id".into(), LINK.to_string()),
            ])
        } else {
            BTreeMap::from([
                ("message".into(), "Some messages were not updated - they may not exist or don't belong to the inbox".into()),
                ("requested_count".into(), "2".into()), ("updated_count".into(), "1".into()),
                ("link_id".into(), LINK.to_string()),
            ])
        };
        assert_eq!(*capture.0.lock().unwrap(), vec![("WARN".into(), fields)]);
    }
    let mut fake = Fake::default();
    let capture = Capture::default();
    update_message_starred_status_batch(&mut fake, vec![MESSAGE], LINK, true)
        .with_subscriber(tracing_subscriber::registry().with(capture.clone()))
        .await
        .unwrap();
    assert_eq!(*capture.0.lock().unwrap(), vec![("WARN".into(), BTreeMap::from([
        ("message".into(), "Some messages were not updated - they may not exist or don't belong to the inbox".into()),
        ("requested_count".into(), "1".into()), ("updated_count".into(), "0".into()),
        ("link_id".into(), LINK.to_string()),
    ]))]);
}
