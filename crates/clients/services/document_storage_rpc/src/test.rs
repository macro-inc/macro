use std::sync::{Arc, Mutex};

use hyper_util::rt::TokioIo;
use macro_rpc::server::{PeerIdentity, ServerBuilder, ServerSettings};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use proptest::prelude::*;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tonic::{Code, transport::Channel};
use uuid::Uuid;

use crate::{
    Cleanup, ErrorCode, ErrorResponse, OwnedEntityKind, OwnedEntityPurge, StarterGuide,
    client::DssRpcClient, proto,
};

const AUTH: &str = "spiffe://macro.com/dev/authentication-service";
const USER: &str = "macro|user@example.com";
const USER_WITHOUT_GUIDE: &str = "macro|other@example.com";
const ID: Uuid = Uuid::from_u128(1);

#[derive(Default)]
struct Storage(Mutex<Vec<String>>);

impl Cleanup for Storage {
    type Error = ErrorResponse;

    async fn delete_user_items(&self, user: &MacroUserIdStr<'_>) -> Result<(), Self::Error> {
        self.0.lock().unwrap().push(format!("delete {user}"));
        Ok(())
    }

    async fn purge_owned_entity(&self, request: OwnedEntityPurge) -> Result<(), Self::Error> {
        self.0.lock().unwrap().push(format!(
            "purge {:?} {} {}",
            request.kind, request.entity_id, request.owner
        ));
        Err(ErrorResponse {
            code: ErrorCode::OwnedElsewhere,
            message: "owner changed",
        })
    }

    async fn purge_team_vault(&self, team_id: Uuid) -> Result<(), Self::Error> {
        self.0.lock().unwrap().push(format!("vault {team_id}"));
        Ok(())
    }

    async fn initialize_starter_docs(
        &self,
        acting_user: &MacroUserIdStr<'_>,
    ) -> Result<Option<StarterGuide>, Self::Error> {
        self.0.lock().unwrap().push(format!("seed {acting_user}"));
        Ok(
            (acting_user.as_ref() != USER_WITHOUT_GUIDE).then(|| StarterGuide {
                document_id: ID,
                document_name: "Starter guide".to_owned(),
            }),
        )
    }
}

async fn connect(storage: Arc<Storage>, identity: Option<&str>) -> Channel {
    let server = crate::server::add_service(ServerBuilder::new(ServerSettings::default()), storage)
        .build()
        .await
        .unwrap();
    let (client_io, server_io) = tokio::io::duplex(1024 * 1024);
    let peer = identity.map(PeerIdentity::new);
    tokio::spawn(async move {
        server
            .serve_connection_from(
                server_io,
                peer,
                TaskTracker::new(),
                CancellationToken::new(),
            )
            .await
    });

    let mut io = Some(client_io);
    tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let stream = io.take();
            async move {
                stream
                    .map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap()
}

#[tokio::test]
async fn cleanup_preserves_arguments_and_outcomes_over_the_wire() {
    let storage = Arc::new(Storage::default());
    let client = DssRpcClient::over_channel(connect(storage.clone(), Some(AUTH)).await);
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();

    client.delete_user_items(&user).await.unwrap();
    let refused = client
        .purge_owned_entity(OwnedEntityPurge {
            kind: OwnedEntityKind::Chat,
            entity_id: ID,
            owner: Owner::Team(ID),
        })
        .await
        .unwrap_err();
    assert_eq!(refused.code(), Some(ErrorCode::OwnedElsewhere));
    client.purge_team_vault(ID).await.unwrap();

    assert_eq!(
        client.initialize_starter_docs(&user).await.unwrap(),
        Some(StarterGuide {
            document_id: ID,
            document_name: "Starter guide".to_owned()
        }),
    );
    let user_without_guide = MacroUserIdStr::parse_from_str(USER_WITHOUT_GUIDE).unwrap();
    assert_eq!(
        client
            .initialize_starter_docs(&user_without_guide)
            .await
            .unwrap(),
        None,
    );
    assert_eq!(
        *storage.0.lock().unwrap(),
        [
            format!("delete {USER}"),
            format!("purge Chat {ID} {ID}"),
            format!("vault {ID}"),
            format!("seed {USER}"),
            format!("seed {USER_WITHOUT_GUIDE}"),
        ],
    );
}

#[tokio::test]
async fn every_method_refuses_an_unapproved_connection() {
    let storage = Arc::new(Storage::default());
    let user = MacroUserIdStr::parse_from_str(USER).unwrap();

    for identity in [
        None,
        Some("spiffe://macro.com/dev/agent-harness-service"),
        Some("spiffe://macro.com/staging/authentication-service"),
        Some("spiffe://macro.com/dev/authentication-service/extra"),
    ] {
        let client = DssRpcClient::over_channel(connect(storage.clone(), identity).await);
        let purge = OwnedEntityPurge {
            kind: OwnedEntityKind::Document,
            entity_id: ID,
            owner: Owner::Team(ID),
        };
        for error in [
            client.delete_user_items(&user).await.unwrap_err(),
            client.purge_owned_entity(purge).await.unwrap_err(),
            client.purge_team_vault(ID).await.unwrap_err(),
            client.initialize_starter_docs(&user).await.unwrap_err(),
        ] {
            assert_eq!(error.grpc_code(), Code::PermissionDenied);
        }
    }
    assert!(storage.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn malformed_requests_are_refused_before_cleanup() {
    let storage = Arc::new(Storage::default());
    let channel = connect(storage.clone(), Some(AUTH)).await;
    let mut client = proto::cleanup_client::CleanupClient::new(channel);
    let errors = [
        client
            .delete_user_items(proto::DeleteUserItemsRequest { user: None })
            .await
            .unwrap_err(),
        client
            .purge_owned_entity(proto::PurgeOwnedEntityRequest {
                kind: 999,
                entity_id: ID.to_string(),
                owner_principal: ID.to_string(),
            })
            .await
            .unwrap_err(),
        client
            .purge_owned_entity(proto::PurgeOwnedEntityRequest {
                kind: proto::OwnedEntityKind::Document.into(),
                entity_id: "invalid".into(),
                owner_principal: ID.to_string(),
            })
            .await
            .unwrap_err(),
        client
            .purge_owned_entity(proto::PurgeOwnedEntityRequest {
                kind: proto::OwnedEntityKind::Document.into(),
                entity_id: ID.to_string(),
                owner_principal: "invalid".into(),
            })
            .await
            .unwrap_err(),
        client
            .purge_team_vault(proto::PurgeTeamVaultRequest {
                team_id: "invalid".into(),
            })
            .await
            .unwrap_err(),
        client
            .initialize_starter_docs(proto::InitializeStarterDocsRequest {
                acting_user: Some(proto::MacroUser {
                    id: "invalid".into(),
                }),
            })
            .await
            .unwrap_err(),
    ];
    for error in errors {
        assert_eq!(error.code(), Code::InvalidArgument);
    }
    assert!(storage.0.lock().unwrap().is_empty());
}

proptest! {
    #[test]
    fn owned_entity_purge_round_trips(entity_id in any::<u128>(), owner_id in any::<u128>()) {
        let request = OwnedEntityPurge {
            kind: OwnedEntityKind::Project,
            entity_id: Uuid::from_u128(entity_id),
            owner: Owner::Team(Uuid::from_u128(owner_id)),
        };
        let wire = proto::PurgeOwnedEntityRequest::from(request.clone());
        prop_assert_eq!(OwnedEntityPurge::try_from(wire), Ok(request));
    }
}
