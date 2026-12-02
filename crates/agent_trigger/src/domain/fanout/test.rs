use std::collections::HashMap;

use super::*;
use agent_correlation::domain::{Correlation, CorrelationError, SessionScope};
use agent_session::domain::lineage::MockSessionLineageRepo;
use macro_user_id::user_id::MacroUserIdStr;
use trigger_context::origin::{AgentActor, Caller, Lineage};

/// Agent invocations and the sessions they ran in.
#[derive(Default)]
pub(crate) struct Invocations(HashMap<Uuid, Uuid>);

impl Invocations {
    /// One invocation, run in `session`.
    pub(crate) fn of(correlation: Uuid, session: Uuid) -> Self {
        Self(HashMap::from([(correlation, session)]))
    }
}

#[async_trait::async_trait]
impl CorrelationRepository for Invocations {
    async fn create(
        &self,
        _: Uuid,
        _: Uuid,
        _: Option<SessionScope>,
    ) -> Result<Uuid, CorrelationError> {
        unreachable!("the guard only reads invocations")
    }

    async fn find(&self, id: Uuid) -> Result<Option<Correlation>, CorrelationError> {
        Ok(self.0.get(&id).map(|&session_id| Correlation {
            session_id,
            agent_id: Uuid::nil(),
            scope: None,
        }))
    }
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("assigner@example.com").unwrap()
}

fn assigned_by(by: Caller) -> TriggerOrigin {
    TriggerOrigin::TaskAssigned {
        by,
        task: "task-1".to_owned(),
    }
}

fn agent(lineage: Lineage) -> Caller {
    Caller::Agent(AgentActor {
        bot: bot_id::BotId::TEST_A,
        on_behalf_of: user(),
        lineage,
    })
}

fn guard(
    invocations: Invocations,
    lineage: MockSessionLineageRepo,
) -> FanoutGuard<MockSessionLineageRepo> {
    FanoutGuard::new(
        Arc::new(invocations),
        lineage,
        MaxFanoutDepth::new(NonZeroU8::new(2).unwrap()),
    )
}

/// A lineage store where `correlation`'s session is `depth` deep in a chain
/// whose root is or is not a teammate.
fn acting_at(depth: u8, teammate: bool) -> (Invocations, MockSessionLineageRepo, Uuid) {
    let correlation = Uuid::now_v7();
    let session = Uuid::now_v7();
    let mut lineage = MockSessionLineageRepo::new();
    lineage
        .expect_acting_session()
        .withf(move |id| *id == session)
        .returning(move |_| {
            Box::pin(async move {
                Ok(Some(ActingSession {
                    session,
                    root: Root::Person { user: user() },
                    depth,
                }))
            })
        });
    lineage
        .expect_is_teammate()
        .returning(move |_| Box::pin(async move { Ok(teammate) }));
    (Invocations::of(correlation, session), lineage, correlation)
}

#[tokio::test]
async fn an_agent_s_assignment_names_the_session_it_acted_from() {
    let (invocations, lineage, correlation) = acting_at(1, false);

    let attributed = guard(invocations, lineage)
        .attribute(assigned_by(agent(Lineage::Unattributed)), Some(correlation))
        .await
        .unwrap();

    let acting = attributed.acting.clone().unwrap();
    assert_eq!(acting.depth, 1);
    assert_eq!(
        attributed.origin,
        assigned_by(agent(Lineage::Session {
            session: acting.session,
            root: Root::Person { user: user() },
        }))
    );
}

#[tokio::test]
async fn an_agent_whose_invocation_names_no_session_stays_unattributed() {
    for correlation in [Some(Uuid::now_v7()), None] {
        let attributed = guard(Invocations::default(), MockSessionLineageRepo::new())
            .attribute(assigned_by(agent(Lineage::Unattributed)), correlation)
            .await
            .unwrap();

        assert_eq!(attributed.origin, assigned_by(agent(Lineage::Unattributed)));
        assert_eq!(attributed.acting, None);
    }
}

#[tokio::test]
async fn a_person_s_assignment_reads_no_lineage() {
    let origin = assigned_by(Caller::Person { user: user() });

    let attributed = guard(Invocations::default(), MockSessionLineageRepo::new())
        .attribute(origin.clone(), Some(Uuid::now_v7()))
        .await
        .unwrap();

    assert_eq!(attributed.origin, origin);
    assert_eq!(attributed.acting, None);
}

#[tokio::test]
async fn a_teammate_s_chain_may_start_sessions_up_to_the_limit_and_no_deeper() {
    let (invocations, lineage, correlation) = acting_at(1, true);
    let within = guard(invocations, lineage)
        .admit(assigned_by(agent(Lineage::Unattributed)), Some(correlation))
        .await
        .unwrap();
    assert!(matches!(within, Admission::Start(_)));

    let (invocations, lineage, correlation) = acting_at(2, true);
    let past = guard(invocations, lineage)
        .admit(assigned_by(agent(Lineage::Unattributed)), Some(correlation))
        .await
        .unwrap();
    assert_eq!(
        past,
        Admission::TooDeep {
            depth: 3,
            max_depth: 2
        }
    );
}

#[tokio::test]
async fn a_chain_a_person_started_is_never_refused_however_deep() {
    let (invocations, lineage, correlation) = acting_at(5, false);

    let admission = guard(invocations, lineage)
        .admit(assigned_by(agent(Lineage::Unattributed)), Some(correlation))
        .await
        .unwrap();

    // It starts as the event gave it: only a teammate's chain is recorded.
    assert_eq!(
        admission,
        Admission::Start(Box::new(Attributed {
            origin: assigned_by(agent(Lineage::Unattributed)),
            acting: None,
        }))
    );
}

#[tokio::test]
async fn a_teammate_s_own_action_and_an_unattributed_agent_for_it_start() {
    let teammate = || {
        let mut lineage = MockSessionLineageRepo::new();
        lineage
            .expect_is_teammate()
            .returning(|_| Box::pin(async { Ok(true) }));
        lineage
    };

    let own = guard(Invocations::default(), teammate())
        .admit(assigned_by(Caller::Person { user: user() }), None)
        .await
        .unwrap();
    assert!(matches!(own, Admission::Start(_)));

    let unattributed = guard(Invocations::default(), teammate())
        .admit(assigned_by(agent(Lineage::Unattributed)), None)
        .await
        .unwrap();
    assert!(matches!(unattributed, Admission::Start(_)));
}

#[tokio::test]
async fn a_project_move_carries_only_a_teammate_chain_s_invocation() {
    let (invocations, lineage, correlation) = acting_at(1, true);
    assert_eq!(
        guard(invocations, lineage)
            .teammate_invocation(Some(correlation))
            .await
            .unwrap(),
        Some(correlation)
    );

    let (invocations, lineage, correlation) = acting_at(1, false);
    assert_eq!(
        guard(invocations, lineage)
            .teammate_invocation(Some(correlation))
            .await
            .unwrap(),
        None
    );

    assert_eq!(
        guard(Invocations::default(), MockSessionLineageRepo::new())
            .teammate_invocation(None)
            .await
            .unwrap(),
        None
    );
}
