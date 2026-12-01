use super::*;
use agent_session::domain::lineage::MockSessionLineageRepo;
use macro_user_id::user_id::MacroUserIdStr;
use trigger_context::origin::{AgentActor, Caller, Lineage};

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

#[tokio::test]
async fn an_agent_s_assignment_names_the_session_it_acted_from() {
    let correlation = Uuid::now_v7();
    let acting = ActingSession {
        session: Uuid::now_v7(),
        root: Root::Person { user: user() },
        depth: 1,
    };
    let mut lineage = MockSessionLineageRepo::new();
    let found = acting.clone();
    lineage
        .expect_acting_session()
        .once()
        .withf(move |id| *id == correlation)
        .return_once(move |_| Box::pin(async move { Ok(Some(found)) }));

    let attributed = attribute(
        assigned_by(agent(Lineage::Unattributed)),
        Some(correlation),
        &lineage,
    )
    .await
    .unwrap();

    assert_eq!(
        attributed,
        Attributed {
            origin: assigned_by(agent(Lineage::Session {
                session: acting.session,
                root: Root::Person { user: user() },
            })),
            acting: Some(acting),
        }
    );
}

#[tokio::test]
async fn an_agent_whose_invocation_names_no_session_stays_unattributed() {
    let mut lineage = MockSessionLineageRepo::new();
    lineage
        .expect_acting_session()
        .once()
        .returning(|_| Box::pin(async { Ok(None) }));

    for correlation in [Some(Uuid::now_v7()), None] {
        let attributed = attribute(
            assigned_by(agent(Lineage::Unattributed)),
            correlation,
            &lineage,
        )
        .await
        .unwrap();

        assert_eq!(attributed.origin, assigned_by(agent(Lineage::Unattributed)));
        assert_eq!(attributed.acting, None);
    }
}

#[tokio::test]
async fn a_person_s_assignment_reads_no_lineage() {
    let origin = assigned_by(Caller::Person { user: user() });

    let attributed = attribute(
        origin.clone(),
        Some(Uuid::now_v7()),
        &MockSessionLineageRepo::new(),
    )
    .await
    .unwrap();

    assert_eq!(attributed.origin, origin);
    assert_eq!(attributed.acting, None);
}

fn guard(lineage: MockSessionLineageRepo) -> FanoutGuard<MockSessionLineageRepo> {
    FanoutGuard::new(lineage, MaxFanoutDepth::new(NonZeroU8::new(2).unwrap()))
}

fn acting_at(depth: u8) -> MockSessionLineageRepo {
    let mut lineage = MockSessionLineageRepo::new();
    lineage.expect_acting_session().returning(move |_| {
        Box::pin(async move {
            Ok(Some(ActingSession {
                session: Uuid::now_v7(),
                root: Root::Person { user: user() },
                depth,
            }))
        })
    });
    lineage
}

#[tokio::test]
async fn an_agent_may_start_sessions_up_to_the_limit_and_no_deeper() {
    let within = guard(acting_at(1))
        .admit(
            assigned_by(agent(Lineage::Unattributed)),
            Some(Uuid::now_v7()),
        )
        .await
        .unwrap();
    assert!(matches!(within, Admission::Start(_)));

    let past = guard(acting_at(2))
        .admit(
            assigned_by(agent(Lineage::Unattributed)),
            Some(Uuid::now_v7()),
        )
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
async fn people_and_unattributed_agents_are_never_refused_for_depth() {
    let person = guard(MockSessionLineageRepo::new())
        .admit(assigned_by(Caller::Person { user: user() }), None)
        .await
        .unwrap();
    assert!(matches!(person, Admission::Start(_)));

    let unattributed = guard(MockSessionLineageRepo::new())
        .admit(assigned_by(agent(Lineage::Unattributed)), None)
        .await
        .unwrap();
    assert!(matches!(unattributed, Admission::Start(_)));
}
