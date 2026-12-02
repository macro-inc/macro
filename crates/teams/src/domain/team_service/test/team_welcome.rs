use uuid::Uuid;

use super::*;
use crate::domain::team_welcome::{NewTeam, TeamWelcome, TeamWelcomeFuture};

const TEAM_ID: Uuid = Uuid::from_u128(0x2_1000);
const OWNER: &str = "macro|creator@example.com";

#[derive(Debug, Default)]
struct RecordingWelcome {
    teams: Mutex<Vec<NewTeam>>,
    fail: bool,
}

impl TeamWelcome for RecordingWelcome {
    fn welcome(&self, team: NewTeam) -> TeamWelcomeFuture<'_> {
        self.teams.lock().unwrap().push(team);
        let fail = self.fail;
        Box::pin(async move {
            if fail {
                return Err(rootcause::report!("welcome failed"));
            }
            Ok(())
        })
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(OWNER).unwrap()
}

fn service(
    welcome: Arc<RecordingWelcome>,
) -> TeamServiceImpl<
    MockTeamRepository,
    MockCustomerRepository,
    RecordingChannelService,
    MockUserRolesAndPermissionsService,
    MockNotificationIngress,
    NoOpCrmEnqueuer,
    NoOpTeamCrmSettingsRepository,
> {
    let mut team_repository =
        MockTeamRepository::new(Vec::new(), "Acme", Arc::new(Mutex::new(Vec::new())));
    team_repository.created_team = Team::new(
        TEAM_ID,
        "Acme".to_string(),
        "ACME".to_string(),
        owner(),
        false,
        false,
    );
    TeamServiceImpl::new(
        team_repository,
        MockCustomerRepository::default(),
        RecordingChannelService::default(),
        MockUserRolesAndPermissionsService::default(),
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
    .with_team_welcome(welcome)
}

#[tokio::test]
async fn creating_a_team_welcomes_it() {
    let welcome = Arc::new(RecordingWelcome::default());

    service(welcome.clone())
        .create_team(&owner(), "Acme", None, true)
        .await
        .unwrap();

    assert_eq!(
        *welcome.teams.lock().unwrap(),
        vec![NewTeam {
            team_id: TEAM_ID,
            name: "Acme".to_string(),
            owner: owner(),
        }]
    );
}

#[tokio::test]
async fn a_failed_welcome_still_creates_the_team() {
    let welcome = Arc::new(RecordingWelcome {
        fail: true,
        ..RecordingWelcome::default()
    });

    let team = service(welcome.clone())
        .create_team(&owner(), "Acme", None, true)
        .await
        .unwrap();

    assert_eq!(*team.id(), TEAM_ID);
    assert_eq!(welcome.teams.lock().unwrap().len(), 1);
}
