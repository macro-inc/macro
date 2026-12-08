use super::*;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Call {
    Deletion,
    Claim,
    Prepare,
    Begin,
    Submit,
    RecordAcceptance,
    Reconcile,
    Complete,
    Release,
    AwaitParent,
    Pause(DeliveryPause),
}

#[derive(Default, Clone, Copy)]
enum PrepareResult {
    #[default]
    Ready,
    Retry,
    Failed,
    AwaitingParent,
}

#[derive(Default, Clone, Copy)]
enum SubmitResult {
    #[default]
    Sent,
    Rejected,
    Uncertain,
}

#[derive(Default, Clone, Copy)]
enum RecordResult {
    #[default]
    Recorded,
    Fenced,
    Error,
}

#[derive(Default, Clone, Copy)]
enum ReconcileResult {
    #[default]
    Found,
    Missing,
    Error,
}

struct Fake {
    calls: Mutex<Vec<Call>>,
    mode: Option<DeliveryMode>,
    prepare_result: PrepareResult,
    submit_result: SubmitResult,
    reconcile_result: ReconcileResult,
    record_result: RecordResult,
    begin_result: bool,
    complete_error: bool,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            calls: Mutex::new(vec![]),
            mode: Some(DeliveryMode::Send),
            prepare_result: PrepareResult::Ready,
            submit_result: SubmitResult::Sent,
            reconcile_result: ReconcileResult::Found,
            record_result: RecordResult::Recorded,
            begin_result: true,
            complete_error: false,
        }
    }
}

impl Fake {
    fn record(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }
}

impl ScheduledDeliveryRepo for Fake {
    type Claim = ();
    type Sent = ();

    async fn reconcile_deletion(&self, _: Uuid, _: Uuid) -> anyhow::Result<()> {
        self.record(Call::Deletion);
        Ok(())
    }

    async fn try_claim(&self, _: Uuid, _: Uuid) -> anyhow::Result<Option<ClaimedDelivery<()>>> {
        self.record(Call::Claim);
        Ok(self.mode.map(|mode| ClaimedDelivery { claim: (), mode }))
    }
    async fn begin_send(&self, _: &()) -> anyhow::Result<bool> {
        self.record(Call::Begin);
        Ok(self.begin_result)
    }
    async fn record_acceptance(&self, _: &(), _: &()) -> anyhow::Result<bool> {
        self.record(Call::RecordAcceptance);
        match self.record_result {
            RecordResult::Recorded => Ok(true),
            RecordResult::Fenced => Ok(false),
            RecordResult::Error => anyhow::bail!("database unavailable"),
        }
    }
    async fn complete(&self, _: &(), _: ()) -> anyhow::Result<()> {
        self.record(Call::Complete);
        anyhow::ensure!(!self.complete_error, "database completion failed");
        Ok(())
    }
    async fn release(&self, _: &()) -> anyhow::Result<()> {
        self.record(Call::Release);
        Ok(())
    }
    async fn await_parent(&self, _: &()) -> anyhow::Result<()> {
        self.record(Call::AwaitParent);
        Ok(())
    }
    async fn pause(&self, _: &(), reason: DeliveryPause) -> anyhow::Result<()> {
        self.record(Call::Pause(reason));
        Ok(())
    }
}

impl ScheduledMessageSender<(), ()> for Fake {
    type Prepared = ();

    async fn prepare(&self, _: &()) -> Result<(), PreparationError> {
        self.record(Call::Prepare);
        match self.prepare_result {
            PrepareResult::Ready => Ok(()),
            PrepareResult::Retry => Err(PreparationError::Retry(anyhow::anyhow!("quota refused"))),
            PrepareResult::Failed => Err(PreparationError::Failed(anyhow::anyhow!(
                "attachment missing"
            ))),
            PrepareResult::AwaitingParent => Err(PreparationError::AwaitingParent),
        }
    }
    async fn send_prepared(&self, _: &(), _: ()) -> Result<(), SubmissionError> {
        self.record(Call::Submit);
        match self.submit_result {
            SubmitResult::Sent => Ok(()),
            SubmitResult::Rejected => Err(SubmissionError::Rejected(anyhow::anyhow!(
                "recipient rejected"
            ))),
            SubmitResult::Uncertain => {
                Err(SubmissionError::Uncertain(anyhow::anyhow!("response lost")))
            }
        }
    }
    async fn reconcile(&self, _: &()) -> anyhow::Result<Option<()>> {
        self.record(Call::Reconcile);
        match self.reconcile_result {
            ReconcileResult::Found => Ok(Some(())),
            ReconcileResult::Missing => Ok(None),
            ReconcileResult::Error => anyhow::bail!("provider search unavailable"),
        }
    }
}

#[tokio::test]
async fn claim_loser_cannot_prepare_submit_or_release_another_worker() {
    let fake = Fake {
        mode: None,
        ..Default::default()
    };
    deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
        .await
        .unwrap();
    assert_eq!(*fake.calls.lock().unwrap(), [Call::Deletion, Call::Claim]);
}

#[tokio::test]
async fn successful_send_records_submission_before_provider_and_its_answer_before_completion() {
    let fake = Fake::default();
    deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            Call::Deletion,
            Call::Claim,
            Call::Prepare,
            Call::Begin,
            Call::Submit,
            Call::RecordAcceptance,
            Call::Complete
        ]
    );
}

#[tokio::test]
async fn transient_preparation_failure_releases_without_crossing_provider_boundary() {
    let fake = Fake {
        prepare_result: PrepareResult::Retry,
        ..Default::default()
    };
    assert!(
        deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
            .await
            .is_err()
    );
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [Call::Deletion, Call::Claim, Call::Prepare, Call::Release]
    );
}

#[tokio::test]
async fn invalid_attachments_pause_for_review_without_submitting() {
    let fake = Fake {
        prepare_result: PrepareResult::Failed,
        ..Default::default()
    };
    deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            Call::Deletion,
            Call::Claim,
            Call::Prepare,
            Call::Pause(DeliveryPause::Failed)
        ]
    );
}

#[tokio::test]
async fn reply_whose_parent_is_still_being_sent_waits_without_submitting_or_failing() {
    let fake = Fake {
        prepare_result: PrepareResult::AwaitingParent,
        ..Default::default()
    };
    deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            Call::Deletion,
            Call::Claim,
            Call::Prepare,
            Call::AwaitParent
        ]
    );
}

#[tokio::test]
async fn worker_that_lost_its_lease_during_preparation_never_submits() {
    let fake = Fake {
        begin_result: false,
        ..Default::default()
    };
    deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [Call::Deletion, Call::Claim, Call::Prepare, Call::Begin]
    );
}

#[tokio::test]
async fn provider_rejection_and_ambiguity_pause_without_granting_another_send() {
    for (submit_result, pause) in [
        (SubmitResult::Rejected, DeliveryPause::Failed),
        (SubmitResult::Uncertain, DeliveryPause::Unconfirmed),
    ] {
        let fake = Fake {
            submit_result,
            ..Default::default()
        };
        deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
            .await
            .unwrap();
        assert_eq!(
            *fake.calls.lock().unwrap(),
            [
                Call::Deletion,
                Call::Claim,
                Call::Prepare,
                Call::Begin,
                Call::Submit,
                Call::Pause(pause)
            ]
        );
    }
}

#[tokio::test]
async fn failed_completion_does_not_release_a_successful_provider_submission() {
    let fake = Fake {
        complete_error: true,
        ..Default::default()
    };
    assert!(
        deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
            .await
            .is_err()
    );
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            Call::Deletion,
            Call::Claim,
            Call::Prepare,
            Call::Begin,
            Call::Submit,
            Call::RecordAcceptance,
            Call::Complete
        ]
    );
}

#[tokio::test]
async fn reconciliation_only_records_delivery_or_keeps_outcome_unconfirmed() {
    for (reconcile_result, last_call, should_error) in [
        (ReconcileResult::Found, Call::Complete, false),
        (
            ReconcileResult::Missing,
            Call::Pause(DeliveryPause::Unconfirmed),
            false,
        ),
        (
            ReconcileResult::Error,
            Call::Pause(DeliveryPause::Unconfirmed),
            true,
        ),
    ] {
        let fake = Fake {
            mode: Some(DeliveryMode::Reconcile),
            reconcile_result,
            ..Default::default()
        };
        let result = deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil()).await;
        assert_eq!(result.is_err(), should_error);
        assert_eq!(
            *fake.calls.lock().unwrap(),
            [Call::Deletion, Call::Claim, Call::Reconcile, last_call]
        );
    }
}

#[tokio::test]
async fn an_unrecorded_provider_answer_never_stops_completion() {
    for record_result in [RecordResult::Fenced, RecordResult::Error] {
        let fake = Fake {
            record_result,
            ..Default::default()
        };
        deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
            .await
            .unwrap();
        assert_eq!(
            fake.calls.lock().unwrap()[4..],
            [Call::Submit, Call::RecordAcceptance, Call::Complete]
        );
    }
}

#[tokio::test]
async fn a_send_past_its_lookup_window_stays_unconfirmed_without_a_provider_lookup() {
    let fake = Fake {
        mode: Some(DeliveryMode::Unresolved),
        ..Default::default()
    };
    deliver_scheduled(&fake, &fake, Uuid::nil(), Uuid::nil())
        .await
        .unwrap();
    assert_eq!(
        *fake.calls.lock().unwrap(),
        [
            Call::Deletion,
            Call::Claim,
            Call::Pause(DeliveryPause::Unconfirmed)
        ]
    );
}
