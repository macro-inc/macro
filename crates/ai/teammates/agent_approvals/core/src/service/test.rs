use super::fakes::*;
use super::*;
use crate::ports::ApprovalEventKind;
use agent_approval_events::AgentApprovalDanger;
use chrono::TimeDelta;

async fn ask(service: &AgentApprovalService) -> AgentApprovalState {
    match service
        .request(&user(AGENT), Ok(body(AgentApprovalDanger::Payment, vec![])))
        .await
        .unwrap()
    {
        Requested::Created(state) => state,
        Requested::Existing(state) => panic!("expected a new request, got {state:?}"),
    }
}

#[tokio::test]
async fn asking_creates_one_open_request_and_asking_again_returns_it() {
    let (service, fakes) = service();
    let created = ask(&service).await;
    assert_eq!(
        created,
        AgentApprovalState {
            request_id: created.request_id,
            status: ApprovalStatus::Open,
            danger: AgentApprovalDanger::Payment,
            expires_at: start() + TimeDelta::hours(1),
            answered_at: None,
            used_at: None,
        }
    );
    let stored = fakes.requests.lock().unwrap()[0].clone();
    assert_eq!(stored.team, TEAM);
    assert_eq!(stored.purpose, "Pay the $40 invoice from Example Hosting?");
    // Naming nobody asks the agent's responsible human.
    assert_eq!(stored.addressed_to, vec![user(OWNER)]);

    let again = service
        .request(&user(AGENT), Ok(body(AgentApprovalDanger::Payment, vec![])))
        .await
        .unwrap();
    assert_eq!(again, Requested::Existing(created.clone()));

    // Another danger is another ask.
    let other = service
        .request(
            &user(AGENT),
            Ok(body(AgentApprovalDanger::SendMoney, vec![TEAMMATE.into()])),
        )
        .await
        .unwrap();
    assert!(matches!(other, Requested::Created(_)));
    assert_eq!(fakes.requests.lock().unwrap().len(), 2);
    assert_eq!(fakes.events.lock().unwrap().len(), 2);

    // Once the open request lapses, asking again makes a new one.
    *fakes.now.lock().unwrap() = start() + TimeDelta::hours(2);
    let renewed = service
        .request(&user(AGENT), Ok(body(AgentApprovalDanger::Payment, vec![])))
        .await
        .unwrap();
    let Requested::Created(renewed) = renewed else {
        panic!("expected a new request after expiry");
    };
    assert_ne!(renewed.request_id, created.request_id);
}

#[tokio::test]
async fn asking_needs_an_admitted_agent_in_the_channel_and_addressees_in_it() {
    let (service, fakes) = service();

    // A person, or any other non-agent caller, is no agent.
    let refused = service
        .request(&user(OWNER), Ok(body(AgentApprovalDanger::Payment, vec![])))
        .await;
    assert_eq!(refused, Err(ApprovalError::InvalidAgent));

    // People outside the channel cannot be asked.
    let refused = service
        .request(
            &user(AGENT),
            Ok(body(AgentApprovalDanger::Payment, vec![OUTSIDER.into()])),
        )
        .await;
    assert_eq!(refused, Err(ApprovalError::Invalid));

    // A channel the agent is not in does not exist for it.
    fakes
        .participants
        .lock()
        .unwrap()
        .retain(|participant| participant != AGENT);
    let refused = service
        .request(&user(AGENT), Ok(body(AgentApprovalDanger::Payment, vec![])))
        .await;
    assert_eq!(refused, Err(ApprovalError::NotFound));

    // A malformed body is refused after admission, and nothing was stored.
    let refused = service
        .request(&user(AGENT), Err(ApprovalError::Invalid))
        .await;
    assert_eq!(refused, Err(ApprovalError::Invalid));
    let mut empty = body(AgentApprovalDanger::Payment, vec![]);
    empty.purpose = "   ".into();
    assert_eq!(
        service.request(&user(AGENT), Ok(empty)).await,
        Err(ApprovalError::Invalid)
    );
    assert!(fakes.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_addressed_person_approves_and_the_agent_uses_it_once() {
    let (service, fakes) = service();
    let created = ask(&service).await;
    let request = created.request_id;

    let card = service.state(&user(OWNER), request).await.unwrap();
    assert!(card.can_answer);
    // A teammate in the channel sees the card but may not answer it.
    let card = service.state(&user(TEAMMATE), request).await.unwrap();
    assert!(!card.can_answer);
    assert_eq!(
        service
            .answer(&user(TEAMMATE), request, Answer::Approve)
            .await,
        Err(ApprovalError::Forbidden)
    );
    // Someone outside the channel cannot see it at all.
    assert_eq!(
        service.state(&user(OUTSIDER), request).await,
        Err(ApprovalError::NotFound)
    );

    // Not approved yet: the agent cannot act.
    assert_eq!(
        service
            .use_approval(
                &user(AGENT),
                request,
                Ok(UseApprovalBody {
                    danger: AgentApprovalDanger::Payment
                })
            )
            .await,
        Err(ApprovalError::NotApproved)
    );

    let approved = service
        .answer(&user(OWNER), request, Answer::Approve)
        .await
        .unwrap();
    assert_eq!(
        approved,
        ApprovalRequestState {
            status: ApprovalStatus::Approved,
            answered_by: Some(user(OWNER)),
            answered_at: Some(start()),
            expires_at: start() + TimeDelta::hours(1),
            can_answer: false,
        }
    );
    // Approving again returns the card; declining now conflicts.
    assert_eq!(
        service.answer(&user(OWNER), request, Answer::Approve).await,
        Ok(approved)
    );
    assert_eq!(
        service.answer(&user(OWNER), request, Answer::Decline).await,
        Err(ApprovalError::NotOpen)
    );
    assert_eq!(
        *fakes.events.lock().unwrap(),
        vec![
            (ApprovalEventKind::Created, request),
            (ApprovalEventKind::Answered, request),
        ]
    );

    // The approval covers only the danger asked about.
    assert_eq!(
        service
            .use_approval(
                &user(AGENT),
                request,
                Ok(UseApprovalBody {
                    danger: AgentApprovalDanger::SendMoney
                })
            )
            .await,
        Err(ApprovalError::DangerMismatch)
    );

    *fakes.now.lock().unwrap() = start() + TimeDelta::minutes(5);
    let used = service
        .use_approval(
            &user(AGENT),
            request,
            Ok(UseApprovalBody {
                danger: AgentApprovalDanger::Payment,
            }),
        )
        .await
        .unwrap();
    assert_eq!(used.status, ApprovalStatus::Approved);
    assert_eq!(used.used_at, Some(start() + TimeDelta::minutes(5)));
    assert_eq!(
        service
            .use_approval(
                &user(AGENT),
                request,
                Ok(UseApprovalBody {
                    danger: AgentApprovalDanger::Payment
                })
            )
            .await,
        Err(ApprovalError::AlreadyUsed)
    );
    assert_eq!(service.agent_request(&user(AGENT), request).await, Ok(used));
}

#[tokio::test]
async fn a_declined_request_cannot_be_used() {
    let (service, _) = service();
    let request = ask(&service).await.request_id;
    let declined = service
        .answer(&user(OWNER), request, Answer::Decline)
        .await
        .unwrap();
    assert_eq!(declined.status, ApprovalStatus::Declined);
    assert_eq!(
        service.answer(&user(OWNER), request, Answer::Approve).await,
        Err(ApprovalError::NotOpen)
    );
    assert_eq!(
        service
            .use_approval(
                &user(AGENT),
                request,
                Ok(UseApprovalBody {
                    danger: AgentApprovalDanger::Payment
                })
            )
            .await,
        Err(ApprovalError::NotApproved)
    );
}

#[tokio::test]
async fn requests_and_approvals_expire_after_an_hour() {
    let (service, fakes) = service();
    let unanswered = ask(&service).await.request_id;
    *fakes.now.lock().unwrap() = start() + TimeDelta::hours(1);
    assert_eq!(
        service.state(&user(OWNER), unanswered).await.unwrap(),
        ApprovalRequestState {
            status: ApprovalStatus::Expired,
            answered_by: None,
            answered_at: None,
            expires_at: start() + TimeDelta::hours(1),
            can_answer: false,
        }
    );
    assert_eq!(
        service
            .answer(&user(OWNER), unanswered, Answer::Approve)
            .await,
        Err(ApprovalError::NotOpen)
    );
    assert_eq!(
        service
            .use_approval(
                &user(AGENT),
                unanswered,
                Ok(UseApprovalBody {
                    danger: AgentApprovalDanger::Payment
                })
            )
            .await,
        Err(ApprovalError::Expired)
    );

    // An approval left unused past the hour no longer authorizes.
    *fakes.now.lock().unwrap() = start() + TimeDelta::hours(2);
    let approved = ask(&service).await.request_id;
    service
        .answer(&user(OWNER), approved, Answer::Approve)
        .await
        .unwrap();
    *fakes.now.lock().unwrap() = start() + TimeDelta::hours(3);
    assert_eq!(
        service
            .use_approval(
                &user(AGENT),
                approved,
                Ok(UseApprovalBody {
                    danger: AgentApprovalDanger::Payment
                })
            )
            .await,
        Err(ApprovalError::Expired)
    );
}

#[tokio::test]
async fn only_the_asking_agent_reads_its_request() {
    let (service, fakes) = service();
    let request = ask(&service).await.request_id;
    fakes.requests.lock().unwrap()[0].agent = user("macro|other-agent@example.test");
    assert_eq!(
        service.agent_request(&user(AGENT), request).await,
        Err(ApprovalError::NotFound)
    );
}

#[tokio::test]
async fn delivery_marks_each_committed_event_delivered_once() {
    let (service, fakes) = service();
    let request = ask(&service).await.request_id;
    service
        .answer(&user(OWNER), request, Answer::Approve)
        .await
        .unwrap();
    assert_eq!(service.deliver_events().await, Ok(2));
    assert_eq!(fakes.delivered.lock().unwrap().len(), 2);
    assert_eq!(service.deliver_events().await, Ok(0));
}
