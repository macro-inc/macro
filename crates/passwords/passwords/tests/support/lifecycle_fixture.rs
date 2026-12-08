use super::fakes::*;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use passwords_core::{models::*, service::PasswordService};
use std::sync::Arc;
use uuid::Uuid;

pub(crate) struct Fixture {
    pub(crate) service: PasswordService,
    pub(crate) repository: Arc<FakeRepository>,
    pub(crate) provider: Arc<FakeProvider>,
    pub(crate) actor: Actor,
    pub(crate) team: TeamId,
    pub(crate) item: ItemId,
}
impl Fixture {
    pub(crate) async fn new() -> Self {
        let repository = Arc::new(FakeRepository::new());
        let provider = Arc::new(FakeProvider::new());
        let actor = Actor {
            user_id: MacroUserIdStr::parse_from_str("macro|creator@example.com")
                .unwrap()
                .into_owned(),
        };
        let team = TeamId(Uuid::now_v7());
        repository
            .memberships
            .lock()
            .unwrap()
            .insert(actor.user_id.to_string(), vec![team]);
        let service = PasswordService {
            setup: Arc::new(crate::test_support::fakes::NoSetup),
            changes: Arc::new(passwords_core::ports::NoVaultChanges),
            repository: repository.clone(),
            provider: provider.clone(),
            availability: Arc::new(FakeAvailability),
        };
        let item = service
            .create(
                &actor,
                team,
                WriteItem {
                    private: true,
                    operation_id: Uuid::now_v7(),
                    name: "Credential".into(),
                    kind: ItemKind::Login,
                    url: None,
                    folder_id: None,
                    favorite: false,
                    expected_version: None,
                    values: SecretValues {
                        username: SecretString("account".into()),
                        password: SecretString("synthetic".into()),
                        notes: SecretString(String::new()),
                        fields: vec![],
                    },
                },
            )
            .await
            .unwrap()
            .id;
        Self {
            service,
            repository,
            provider,
            actor,
            team,
            item,
        }
    }
}
