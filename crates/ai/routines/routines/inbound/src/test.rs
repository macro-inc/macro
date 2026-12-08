use super::*;
use routines_core::{RoutineConfiguration, RoutineDetails, RoutineInfo};
use std::sync::Mutex;

/// Records the cascade each launch ran in.
#[derive(Default)]
struct Launches(Mutex<Vec<Option<agent_attribution::Cascade>>>);

#[async_trait]
impl RoutineService for Launches {
    async fn create(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
        _: &RoutineConfiguration,
    ) -> anyhow::Result<RoutineInfo> {
        anyhow::bail!("not used")
    }
    async fn list(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
    ) -> anyhow::Result<Vec<RoutineInfo>> {
        Ok(Vec::new())
    }
    async fn read(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
        _: Uuid,
    ) -> anyhow::Result<RoutineDetails> {
        anyhow::bail!("not used")
    }
    async fn update(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
        _: Uuid,
        _: &RoutineConfiguration,
    ) -> anyhow::Result<RoutineInfo> {
        anyhow::bail!("not used")
    }
    async fn set_enabled(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
        _: Uuid,
        _: bool,
    ) -> anyhow::Result<RoutineInfo> {
        anyhow::bail!("not used")
    }
    async fn delete(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
        _: Uuid,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn run_now(
        &self,
        _: &macro_user_id::user_id::MacroUserIdStr<'static>,
        id: Uuid,
    ) -> anyhow::Result<RoutineRunStarted> {
        self.0
            .lock()
            .unwrap()
            .push(agent_attribution::context::current_cascade());
        Ok(RoutineRunStarted {
            routine_id: id,
            resource: None,
        })
    }
}

/// An agent session inside a routine run launches routines in the run's
/// chain; any other session launches them as a chain of their own.
#[tokio::test]
async fn run_routine_launches_in_the_calling_sessions_cascade() {
    let launches = Arc::new(Launches::default());
    let cascade = agent_attribution::Cascade::root(Uuid::from_u128(1), Uuid::from_u128(2));
    let user =
        macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap();
    for session_cascade in [Some(cascade), None] {
        let context = RoutineToolContext {
            service: Some(Arc::clone(&launches) as Arc<dyn RoutineService>),
            cascade: session_cascade,
        };
        RunRoutine {
            routine_id: Uuid::from_u128(3),
        }
        .call(ServiceContext(context), RequestContext::new(user.clone()))
        .await
        .unwrap();
    }
    assert_eq!(*launches.0.lock().unwrap(), vec![Some(cascade), None]);
}
