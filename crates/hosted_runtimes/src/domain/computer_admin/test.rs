//! The computers commands over a recording computer operator.

use std::sync::Mutex;

use chrono::{TimeZone, Utc};
use uuid::Uuid;

use super::*;
use crate::domain::enrollment::EnrollmentGeneration;
use crate::domain::moves::MoveId;

const AGENT: &str = "macro|agent@agents.example.com";

fn computer() -> ComputerId {
    ComputerId::new_from_uuid(Uuid::from_u128(1))
}

fn host(n: u128) -> HostId {
    HostId::new(Uuid::from_u128(n))
}

/// Records what it was asked; answers as a running fleet would.
#[derive(Default)]
struct RecordingOperations {
    asked: Mutex<Vec<String>>,
}

impl RecordingOperations {
    fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

fn moving(to_host: HostId, by: &str) -> ComputerMove {
    ComputerMove {
        id: MoveId::new(Uuid::from_u128(9)),
        computer_id: computer(),
        from_host: host(1),
        to_host,
        stage: MoveStage::Seeding,
        ticket: None,
        rounds: 0,
        last_round_bytes: None,
        was_running: None,
        flipped_at: None,
        error: None,
        created_by: by.to_owned(),
        created_at: Utc.timestamp_opt(1_800_000_000, 0).unwrap(),
    }
}

impl AgentRedeliveries for RecordingOperations {
    async fn redeliver_agent(
        &self,
        computer_id: ComputerId,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("redeliver {computer_id}"));
        Ok(AgentRedelivery::new(
            computer_id,
            EnrollmentGeneration::new(3),
            true,
        ))
    }

    async fn redeliver_agent_of(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<AgentRedelivery, AgentRedeliveryError> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("redeliver {}", agent.as_ref()));
        Err(AgentRedeliveryError::NotRedeliverable(
            NotRedeliverable::GuestDisconnected,
        ))
    }
}

impl ComputerOperations for RecordingOperations {
    async fn list(&self, query: &ComputerQuery) -> Result<Vec<ComputerFacts>, ComputerError> {
        self.asked.lock().unwrap().push(format!("list {query:?}"));
        Ok(Vec::new())
    }

    async fn show(&self, computer: ComputerId) -> Result<Option<ComputerFacts>, ComputerError> {
        self.asked.lock().unwrap().push(format!("show {computer}"));
        Ok(None)
    }

    async fn start_move(
        &self,
        computer: ComputerId,
        to_host: HostId,
        by: &str,
    ) -> Result<ComputerMove, ComputerError> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("move {computer} {to_host}"));
        Ok(moving(to_host, by))
    }

    async fn moves_of(&self, computer: ComputerId) -> Result<Vec<ComputerMove>, ComputerError> {
        self.asked.lock().unwrap().push(format!("moves {computer}"));
        Ok(vec![moving(host(2), CONTROL_PLANE_CALLER)])
    }

    async fn retry(&self, computer: ComputerId) -> Result<ComputerStatusKind, ComputerError> {
        self.asked.lock().unwrap().push(format!("retry {computer}"));
        Err(ComputerError::NotFound)
    }

    async fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<WakeFound, ComputerError> {
        self.asked
            .lock()
            .unwrap()
            .push(format!("wake {}", agent.as_ref()));
        Ok(WakeFound::Woken)
    }
}

fn admin() -> (Arc<RecordingOperations>, ComputerAdmin<RecordingOperations>) {
    let operations = Arc::new(RecordingOperations::default());
    (
        Arc::clone(&operations),
        ComputerAdmin::new(Some(operations)),
    )
}

#[tokio::test]
async fn a_confirmed_move_starts_as_the_control_plane() {
    let (operations, admin) = admin();

    let outcome = admin
        .run(ComputerCommand::Move {
            computer: computer(),
            to_host: host(2),
            confirm: computer(),
        })
        .await
        .unwrap();

    let ComputerOutcome::Moving { moving } = outcome else {
        panic!("not a move: {outcome:?}");
    };
    assert_eq!(moving.to_host, host(2));
    assert_eq!(moving.stage, MoveStage::Seeding);
    assert_eq!(
        operations.asked(),
        vec![format!("move {} {}", computer(), host(2))]
    );
}

#[tokio::test]
async fn an_unconfirmed_write_reaches_no_computer() {
    let (operations, admin) = admin();
    let other = ComputerId::new_from_uuid(Uuid::from_u128(2));

    let moved = admin
        .run(ComputerCommand::Move {
            computer: computer(),
            to_host: host(2),
            confirm: other,
        })
        .await
        .unwrap_err();
    let retried = admin
        .run(ComputerCommand::Retry {
            computer: computer(),
            confirm: other,
        })
        .await
        .unwrap_err();
    let redelivered = admin
        .run(ComputerCommand::Redeliver {
            teammate: Teammate::Agent {
                user_id: AGENT.to_owned(),
            },
            confirm: "macro|other@agents.example.com".to_owned(),
        })
        .await
        .unwrap_err();

    for error in [moved, retried, redelivered] {
        assert!(matches!(error, ComputerAdminError::Unconfirmed), "{error}");
        assert!(!error.to_string().contains('@'), "{error}");
    }
    assert!(operations.asked().is_empty());
}

#[tokio::test]
async fn a_redelivery_by_computer_reports_what_it_handed_over() {
    let (_, admin) = admin();

    let outcome = admin
        .run(ComputerCommand::Redeliver {
            teammate: Teammate::Computer {
                computer: computer(),
            },
            confirm: computer().to_string(),
        })
        .await
        .unwrap();

    assert_eq!(
        outcome,
        ComputerOutcome::Redelivered {
            computer: computer(),
            generation: EnrollmentGeneration::new(3),
            delivered: true,
            revocation: Revocation::Pending,
        }
    );
}

#[tokio::test]
async fn a_refused_redelivery_says_why() {
    let (_, admin) = admin();

    let error = admin
        .run(ComputerCommand::Redeliver {
            teammate: Teammate::Agent {
                user_id: AGENT.to_owned(),
            },
            confirm: AGENT.to_owned(),
        })
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        ComputerAdminError::NotRedeliverable(NotRedeliverable::GuestDisconnected)
    ));
}

#[tokio::test]
async fn reads_and_wakes_need_no_confirmation() {
    let (operations, admin) = admin();

    let moves = admin
        .run(ComputerCommand::Moves {
            computer: computer(),
        })
        .await
        .unwrap();
    let woken = admin
        .run(ComputerCommand::Wake {
            user_id: AGENT.to_owned(),
        })
        .await
        .unwrap();
    let missing = admin
        .run(ComputerCommand::Retry {
            computer: computer(),
            confirm: computer(),
        })
        .await
        .unwrap_err();

    assert!(matches!(moves, ComputerOutcome::Moves { moves } if moves.len() == 1));
    assert_eq!(
        woken,
        ComputerOutcome::Wake {
            found: WakeFound::Woken
        }
    );
    assert!(matches!(missing, ComputerAdminError::NotFound));
    assert_eq!(operations.asked().len(), 3);
}

#[tokio::test]
async fn a_service_without_a_fleet_refuses_every_command() {
    let admin = ComputerAdmin::<RecordingOperations>::new(None);

    let error = admin
        .run(ComputerCommand::Moves {
            computer: computer(),
        })
        .await
        .unwrap_err();

    assert!(matches!(error, ComputerAdminError::NoFleet));
}

#[tokio::test]
async fn a_malformed_user_id_is_refused() {
    let (operations, admin) = admin();

    let error = admin
        .run(ComputerCommand::Wake {
            user_id: "agent".to_owned(),
        })
        .await
        .unwrap_err();

    assert!(matches!(error, ComputerAdminError::UserId));
    assert!(operations.asked().is_empty());
}

#[test]
fn a_command_naming_an_agent_has_no_span_target() {
    let wake = ComputerCommand::Wake {
        user_id: AGENT.to_owned(),
    };
    let by_computer = ComputerCommand::Retry {
        computer: computer(),
        confirm: computer(),
    };

    assert_eq!(wake.target(), None);
    assert_eq!(by_computer.target(), Some(computer().to_string()));
}

#[tokio::test]
async fn showing_an_unknown_computer_is_not_found() {
    let (_, admin) = admin();

    let error = admin
        .run(ComputerCommand::Show {
            computer: computer(),
        })
        .await
        .unwrap_err();

    assert!(matches!(error, ComputerAdminError::NotFound));
}

#[tokio::test]
async fn a_list_passes_its_filters_with_the_agent_parsed_and_the_limit_bounded() {
    let (operations, admin) = admin();

    admin
        .run(ComputerCommand::List {
            search: ComputerSearch {
                host: Some(host(2)),
                team: Some(Uuid::from_u128(7)),
                agent: Some(AGENT.to_owned()),
                hibernated: Some(true),
                limit: Some(250),
            },
        })
        .await
        .unwrap();
    admin
        .run(ComputerCommand::List {
            search: ComputerSearch::default(),
        })
        .await
        .unwrap();

    let expected = |query: ComputerQuery| format!("list {query:?}");
    assert_eq!(
        operations.asked(),
        vec![
            expected(ComputerQuery {
                host: Some(host(2)),
                team: Some(Uuid::from_u128(7)),
                agent: Some(MacroUserIdStr::try_from(AGENT.to_owned()).unwrap()),
                hibernated: Some(true),
                limit: MAX_LISTED_COMPUTERS,
            }),
            expected(ComputerQuery {
                host: None,
                team: None,
                agent: None,
                hibernated: None,
                limit: MAX_LISTED_COMPUTERS,
            }),
        ]
    );
}

#[tokio::test]
async fn a_list_by_something_that_is_not_a_user_id_is_refused_before_the_store() {
    let (operations, admin) = admin();

    let refused = admin
        .run(ComputerCommand::List {
            search: ComputerSearch {
                agent: Some("not a user id".to_owned()),
                ..ComputerSearch::default()
            },
        })
        .await;

    assert!(matches!(refused, Err(ComputerAdminError::UserId)));
    assert!(operations.asked().is_empty());
}
