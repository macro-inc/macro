//! Sends past the caps: queued, sent by the relay, cancelled.

use super::*;
use crate::domain::service::queued::SEND_LEASE;

#[tokio::test]
async fn a_send_past_the_hourly_cap_is_queued_until_the_oldest_send_leaves_the_hour() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }
    let oldest = service.repository.lock().sends[ada.as_ref()][0].1;

    let over = service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();

    let queued = service.repository.unsent();
    assert_eq!(queued.len(), 1);
    assert_eq!(
        over,
        SendOutcome::Queued(QueuedSend {
            id: QueueEntry::queued_id(queued[0].send_key.unwrap()),
            send_at: oldest + chrono::Duration::hours(1),
        })
    );
    assert_eq!(queued[0].message.send_state, Some(SendState::Queued));
    assert_eq!(queued[0].message.subject, "Hello");
    assert_eq!(service.provider.lock().sends.len(), 10);
}

#[tokio::test]
async fn a_send_past_the_daily_cap_is_queued_until_the_oldest_send_leaves_the_day() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    // Four hours of ten sends each: the hourly cap fits each, the fourth
    // fills the day.
    for hour in 0..4 {
        for key in 0..10 {
            service
                .send(&ada, Uuid::from_u128(hour * 100 + key), message())
                .await
                .unwrap();
        }
        service.repository.rewind(chrono::Duration::hours(2));
    }
    let oldest = service.repository.lock().sends[ada.as_ref()][0].1;

    let over = service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();

    let SendOutcome::Queued(queued) = over else {
        panic!("not queued: {over:?}");
    };
    assert_eq!(queued.send_at, oldest + chrono::Duration::hours(24));
    assert_eq!(service.provider.lock().sends.len(), 40);
}

#[tokio::test]
async fn a_send_the_providers_hourly_cap_refuses_is_queued_for_the_hour() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service
        .provider
        .lock()
        .send_errors
        .push_back(ProviderError::SendLimit);

    let refused = service
        .send(&ada, Uuid::from_u128(1), message())
        .await
        .unwrap();

    let counted_at = service.repository.lock().sends[ada.as_ref()][0].1;
    let SendOutcome::Queued(queued) = refused else {
        panic!("not queued: {refused:?}");
    };
    assert_eq!(queued.send_at, counted_at + chrono::Duration::hours(1));
    assert!(service.provider.lock().sends.is_empty());
}

#[tokio::test]
async fn a_retried_queued_send_answers_the_same_queued_send() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }

    let first = service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();
    service.repository.rewind(chrono::Duration::minutes(10));
    let retried = service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();

    assert!(matches!(first, SendOutcome::Queued(_)));
    assert_eq!(
        retried,
        SendOutcome::Queued(QueuedSend {
            id: service.repository.unsent()[0].message.message_id.clone(),
            send_at: service.repository.unsent()[0].message.send_at.unwrap(),
        })
    );
    assert_eq!(service.repository.unsent().len(), 1);
}

#[tokio::test]
async fn the_101st_queued_send_is_refused_as_queue_full() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }
    for key in 100..200 {
        let queued = service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
        assert!(matches!(queued, SendOutcome::Queued(_)));
    }

    let full = service.send(&ada, Uuid::from_u128(1000), message()).await;
    let caps = service.send_caps(&ada).await.unwrap();

    assert!(matches!(full, Err(AgentMailboxError::QueueFull)));
    assert_eq!(
        caps.queued,
        QueueUse {
            count: 100,
            limit: 100
        }
    );
    assert_eq!(caps.hour.used, 10);
    assert_eq!(caps.day.used, 10);
}

#[tokio::test]
async fn a_due_queued_send_goes_out_once_under_its_stored_key() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }
    service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();
    let send_key = service.repository.unsent()[0].send_key.unwrap();
    let queued_id = QueueEntry::queued_id(send_key).0;
    assert_eq!(
        service.changes.take().last(),
        Some(&(ada.as_ref().to_owned(), vec![queued_id.clone()])),
        "queueing is a hint"
    );
    service.repository.rewind(chrono::Duration::hours(2));

    let first_round = service.send_due().await.unwrap();
    let second_round = service.send_due().await.unwrap();
    let retried = service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();

    // Claimed (now sending), then sent: the queued entry goes, the sent one
    // comes. Nothing after that changes the index.
    assert_eq!(
        service.changes.take(),
        vec![
            (ada.as_ref().to_owned(), vec![queued_id.clone()]),
            (
                ada.as_ref().to_owned(),
                vec![queued_id, format!("sent-{send_key}")]
            ),
        ]
    );

    assert_eq!(first_round, 1);
    assert_eq!(second_round, 0);
    assert_eq!(service.provider.lock().sends.len(), 11);
    assert_eq!(service.provider.lock().sends.last(), Some(&send_key));
    assert!(service.repository.unsent().is_empty());
    let sent_id = ProviderMessageId(format!("sent-{send_key}"));
    let indexed = service.indexed_message(&ada, &sent_id).await.unwrap();
    assert_eq!(indexed.send_state, Some(SendState::Sent));
    assert_eq!(indexed.send_at, None);
    assert_eq!(
        retried,
        SendOutcome::Sent(SentMessage {
            id: sent_id,
            thread_id: None,
        }),
        "a retry after it went out answers the sent message"
    );
}

#[tokio::test]
async fn a_queued_send_still_past_a_cap_is_put_off_until_both_fit() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }
    service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();
    let oldest = service.repository.lock().sends[ada.as_ref()][0].1;
    // Due early, as if another send counted in the hour meanwhile.
    service
        .repository
        .lock()
        .indexed
        .iter_mut()
        .for_each(|stored| {
            if stored.message.send_state == Some(SendState::Queued) {
                stored.message.send_at = Some(Utc::now() - chrono::Duration::seconds(1));
            }
        });

    let sent = service.send_due().await.unwrap();

    assert_eq!(sent, 0);
    assert_eq!(service.provider.lock().sends.len(), 10);
    let queued = service.repository.unsent();
    assert_eq!(queued[0].message.send_state, Some(SendState::Queued));
    assert_eq!(
        queued[0].message.send_at,
        Some(oldest + chrono::Duration::hours(1))
    );
    assert_eq!(queued[0].attempts, 0);
}

#[tokio::test]
async fn a_queued_send_the_provider_cannot_take_now_is_retried_later() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }
    service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap();
    service.repository.rewind(chrono::Duration::hours(2));
    service
        .provider
        .lock()
        .send_errors
        .push_back(ProviderError::Unavailable);
    service.changes.take();
    let before = Utc::now();

    let sent = service.send_due().await.unwrap();

    let queued = service.repository.unsent();
    let queued_id = QueueEntry::queued_id(queued[0].send_key.unwrap()).0;
    assert_eq!(
        service.changes.take(),
        vec![
            (ada.as_ref().to_owned(), vec![queued_id.clone()]),
            (ada.as_ref().to_owned(), vec![queued_id]),
        ],
        "claimed, then back in the queue"
    );
    assert_eq!(sent, 0);
    assert_eq!(queued[0].message.send_state, Some(SendState::Queued));
    assert_eq!(queued[0].attempts, 1);
    let send_at = queued[0].message.send_at.unwrap();
    assert!(send_at >= before + chrono::Duration::seconds(2));
    assert!(send_at <= Utc::now() + chrono::Duration::seconds(2));
}

#[tokio::test]
async fn a_queued_reply_the_provider_rejects_fails_for_good() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    service.address(&ada).await.unwrap();
    service.provider.lock().messages.push(MailMessage {
        id: ProviderMessageId("msg-1".to_owned()),
        mailbox: ProviderMailboxId("inbox-ada-lovelace".to_owned()),
        thread_id: Some("thread-1".to_owned()),
        direction: MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec!["ada-lovelace@example.net".to_owned()],
        cc: vec![],
        subject: "Lunch?".to_owned(),
        text_body: Some("Lunch?".to_owned()),
        html_body: None,
        created_at: None,
        injection_risk: InjectionRisk::None,
        headers: BTreeMap::new(),
        attachment_count: 0,
    });
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }
    let reply = ReplyMessage {
        text_body: "Yes".to_owned(),
    };
    let queued = service
        .reply(
            &ada,
            &ProviderMessageId("msg-1".to_owned()),
            Uuid::from_u128(1000),
            reply.clone(),
        )
        .await
        .unwrap();
    service.repository.rewind(chrono::Duration::hours(2));
    service
        .provider
        .lock()
        .send_errors
        .push_back(ProviderError::Rejected);
    service.changes.take();

    let sent = service.send_due().await.unwrap();
    let retried = service
        .reply(
            &ada,
            &ProviderMessageId("msg-1".to_owned()),
            Uuid::from_u128(1000),
            reply,
        )
        .await;

    let SendOutcome::Queued(queued) = queued else {
        panic!("not queued");
    };
    assert_eq!(
        service.changes.take(),
        vec![
            (ada.as_ref().to_owned(), vec![queued.id.0.clone()]),
            (ada.as_ref().to_owned(), vec![queued.id.0.clone()]),
        ],
        "claimed, then failed"
    );
    assert_eq!(sent, 0);
    let failed = service.repository.unsent();
    assert_eq!(failed[0].message.send_state, Some(SendState::Failed));
    assert_eq!(failed[0].message.subject, "Re: Lunch?");
    assert_eq!(failed[0].failure, Some(SendFailure::Rejected));
    assert!(matches!(retried, Err(AgentMailboxError::Rejected)));
    assert_eq!(service.provider.lock().sends.len(), 10);
}

#[tokio::test]
async fn a_cancel_removes_a_queued_send_and_finds_no_sent_one() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    let mut sent = Vec::new();
    for key in 0..10 {
        sent.push(
            service
                .send(&ada, Uuid::from_u128(key), message())
                .await
                .unwrap(),
        );
    }
    let SendOutcome::Queued(queued) = service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap()
    else {
        panic!("not queued");
    };
    let SendOutcome::Sent(first_sent) = &sent[0] else {
        panic!("not sent");
    };
    service.changes.take();

    let cancelled = service.cancel_queued(&ada, &queued.id).await;
    let again = service.cancel_queued(&ada, &queued.id).await;
    let not_queued = service.cancel_queued(&ada, &first_sent.id).await;
    service.repository.rewind(chrono::Duration::hours(2));
    let round = service.send_due().await.unwrap();

    assert!(cancelled.is_ok());
    assert_eq!(
        service.changes.take(),
        vec![(ada.as_ref().to_owned(), vec![queued.id.0.clone()])],
        "only the cancel that removed it is a hint"
    );
    assert!(matches!(again, Err(AgentMailboxError::NotFound)));
    assert!(matches!(not_queued, Err(AgentMailboxError::NotFound)));
    assert_eq!(round, 0);
    assert!(service.repository.unsent().is_empty());
    assert_eq!(service.provider.lock().sends.len(), 10);
}

#[tokio::test]
async fn a_send_the_relay_is_sending_cannot_be_cancelled_and_still_goes_out_once() {
    let service = service();
    let ada = user("macro|ada@agents.macro.invalid");
    for key in 0..10 {
        service
            .send(&ada, Uuid::from_u128(key), message())
            .await
            .unwrap();
    }
    let SendOutcome::Queued(queued) = service
        .send(&ada, Uuid::from_u128(1000), message())
        .await
        .unwrap()
    else {
        panic!("not queued");
    };
    let send_key = service.repository.unsent()[0].send_key.unwrap();
    service.repository.rewind(chrono::Duration::hours(2));
    // A relay claims it and stops before sending: it is `sending` under its lease.
    let claimed = service
        .repository
        .claim_due_sends(10, SEND_LEASE)
        .await
        .unwrap();

    let cancel = service.cancel_queued(&ada, &queued.id).await;
    let during_lease = service.send_due().await.unwrap();
    service
        .repository
        .rewind(SEND_LEASE + chrono::Duration::seconds(1));
    let after_lease = service.send_due().await.unwrap();
    let again = service.send_due().await.unwrap();

    assert_eq!(claimed.len(), 1);
    assert!(matches!(cancel, Err(AgentMailboxError::SendInProgress)));
    assert_eq!(
        during_lease, 0,
        "no other relay takes it while its lease runs"
    );
    assert_eq!(after_lease, 1, "an expired claim is taken again");
    assert_eq!(again, 0);
    assert_eq!(service.provider.lock().sends.len(), 11);
    assert_eq!(service.provider.lock().sends.last(), Some(&send_key));
    let sent = service
        .indexed_message(&ada, &ProviderMessageId(format!("sent-{send_key}")))
        .await
        .unwrap();
    assert_eq!(sent.send_state, Some(SendState::Sent));
}
