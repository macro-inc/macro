//! Uploaded images and videos attached without a size are measured before
//! they are stored, so every client can reserve their space.
use super::*;

/// Sizes by file id; a missing id has an unreadable header, `ERROR` fails.
#[derive(Clone, Default)]
struct Sizes {
    known: HashMap<Uuid, StaticMediaSize>,
    asked: Arc<Mutex<Vec<(StaticMediaKind, Uuid)>>>,
}

const ERROR: Uuid = Uuid::from_u128(99);

#[async_trait::async_trait]
impl StaticMediaSizes for Sizes {
    async fn size(
        &self,
        kind: StaticMediaKind,
        file_id: Uuid,
    ) -> Result<Option<StaticMediaSize>, rootcause::Report> {
        self.asked.lock().unwrap().push((kind, file_id));
        if file_id == ERROR {
            return Err(rootcause::report!("storage is down"));
        }
        Ok(self.known.get(&file_id).copied())
    }
}

fn attachment(entity_type: &str, id: u128, size: Option<(i32, i32)>) -> NewAttachment {
    NewAttachment {
        entity_type: entity_type.into(),
        entity_id: Uuid::from_u128(id).to_string(),
        width: size.map(|(width, _)| width),
        height: size.map(|(_, height)| height),
    }
}

fn sizes() -> Sizes {
    Sizes {
        known: HashMap::from([
            (
                Uuid::from_u128(1),
                StaticMediaSize {
                    width: 1200,
                    height: 900,
                },
            ),
            (
                Uuid::from_u128(2),
                StaticMediaSize {
                    width: 1080,
                    height: 1920,
                },
            ),
        ]),
        ..Default::default()
    }
}

fn channel_repo() -> Repo {
    let mut repo = fixture();
    repo.message.parent = MessageParent::Channel(Uuid::from_u128(20));
    repo
}

fn stored_sizes(attachments: &[NewAttachment]) -> Vec<(String, Option<i32>, Option<i32>)> {
    attachments
        .iter()
        .map(|a| (a.entity_type.clone(), a.width, a.height))
        .collect()
}

#[tokio::test]
async fn uploads_posted_without_a_size_are_stored_with_the_files_size() {
    let repo = channel_repo();
    let sizes = sizes();
    let service = MessageService::new(repo.clone(), Events::default())
        .with_references(ReferenceAccess {
            allowed: true,
            checked: Arc::default(),
        })
        .with_media_sizes(sizes.clone());
    let mut input = post_input();
    input.attachments = vec![
        attachment("static/image", 1, None),
        attachment("static/video", 2, None),
        // A size the sender gave is kept without reading the file.
        attachment("static/image", 3, Some((640, 480))),
        attachment("static/audio", 4, None),
        attachment("document", 5, None),
    ];

    service.post(channel_access(), input).await.unwrap();

    let creates = repo.creates.lock().unwrap();
    assert_eq!(
        stored_sizes(&creates[0].input.attachments),
        [
            ("static/image".into(), Some(1200), Some(900)),
            ("static/video".into(), Some(1080), Some(1920)),
            ("static/image".into(), Some(640), Some(480)),
            ("static/audio".into(), None, None),
            ("document".into(), None, None),
        ]
    );
    let mut asked = sizes.asked.lock().unwrap().clone();
    asked.sort_by_key(|(_, id)| *id);
    assert_eq!(
        asked,
        [
            (StaticMediaKind::Image, Uuid::from_u128(1)),
            (StaticMediaKind::Video, Uuid::from_u128(2)),
        ]
    );
}

#[tokio::test]
async fn an_upload_that_cant_be_measured_still_posts_without_a_size() {
    let repo = channel_repo();
    let service = MessageService::new(repo.clone(), Events::default())
        .with_references(ReferenceAccess {
            allowed: true,
            checked: Arc::default(),
        })
        .with_media_sizes(sizes());
    let mut input = post_input();
    input.attachments = vec![
        attachment("static/image", 98, None),
        attachment("static/image", 99, None),
        attachment("static/image", 1, None),
    ];

    service.post(channel_access(), input).await.unwrap();

    let creates = repo.creates.lock().unwrap();
    assert_eq!(
        stored_sizes(&creates[0].input.attachments),
        [
            ("static/image".into(), None, None),
            ("static/image".into(), None, None),
            ("static/image".into(), Some(1200), Some(900)),
        ]
    );
}

#[tokio::test]
async fn uploads_added_by_an_edit_are_measured() {
    let mut repo = channel_repo();
    repo.message.attachments = vec![MessageAttachment {
        id: Uuid::from_u128(601),
        entity_type: "static/image".into(),
        entity_id: Uuid::from_u128(3).to_string(),
        width: Some(640),
        height: Some(480),
        created_at: Utc::now(),
    }];
    let service = MessageService::new(repo.clone(), Events::default())
        .with_references(ReferenceAccess {
            allowed: true,
            checked: Arc::default(),
        })
        .with_media_sizes(sizes());

    service
        .patch(
            channel_access(),
            repo.message.id,
            MessagePatch {
                attachments: AttachmentChange::Delta {
                    remove: vec![],
                    add: vec![attachment("static/image", 1, None)],
                },
                ..Default::default()
            },
        )
        .await
        .unwrap();
    service
        .patch(
            channel_access(),
            repo.message.id,
            MessagePatch {
                attachments: AttachmentChange::Replace(vec![attachment("static/video", 2, None)]),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    let edits = repo.edits.lock().unwrap();
    assert_eq!(
        stored_sizes(edits[0].attachments.as_deref().unwrap()),
        [
            ("static/image".into(), Some(640), Some(480)),
            ("static/image".into(), Some(1200), Some(900)),
        ]
    );
    assert_eq!(
        stored_sizes(edits[1].attachments.as_deref().unwrap()),
        [("static/video".into(), Some(1080), Some(1920))]
    );
}

#[tokio::test]
async fn files_already_on_the_message_keep_their_stored_size_without_a_read() {
    let mut repo = channel_repo();
    let kept = |id: u128, file: u128, size: Option<(i32, i32)>| MessageAttachment {
        id: Uuid::from_u128(id),
        entity_type: "static/image".into(),
        entity_id: Uuid::from_u128(file).to_string(),
        width: size.map(|(width, _)| width),
        height: size.map(|(_, height)| height),
        created_at: Utc::now(),
    };
    // File 1 was stored before sizes were measured; reading it now would
    // change its identity in the repository and announce a remove and add.
    repo.message.attachments = vec![kept(601, 3, Some((640, 480))), kept(602, 1, None)];
    let sizes = sizes();
    let service = MessageService::new(repo.clone(), Events::default())
        .with_references(ReferenceAccess {
            allowed: true,
            checked: Arc::default(),
        })
        .with_media_sizes(sizes.clone());

    service
        .patch(
            channel_access(),
            repo.message.id,
            MessagePatch {
                attachments: AttachmentChange::Replace(vec![
                    attachment("static/image", 3, None),
                    attachment("static/image", 1, None),
                    attachment("static/video", 2, None),
                ]),
                ..Default::default()
            },
        )
        .await
        .unwrap();

    let edits = repo.edits.lock().unwrap();
    assert_eq!(
        stored_sizes(edits[0].attachments.as_deref().unwrap()),
        [
            ("static/image".into(), Some(640), Some(480)),
            ("static/image".into(), None, None),
            ("static/video".into(), Some(1080), Some(1920)),
        ]
    );
    assert_eq!(
        *sizes.asked.lock().unwrap(),
        [(StaticMediaKind::Video, Uuid::from_u128(2))]
    );
}

#[tokio::test]
async fn a_measured_side_of_zero_is_not_stored() {
    let repo = channel_repo();
    let mut sizes = sizes();
    sizes.known.insert(
        Uuid::from_u128(5),
        StaticMediaSize {
            width: 0,
            height: 900,
        },
    );
    let service = MessageService::new(repo.clone(), Events::default())
        .with_references(ReferenceAccess {
            allowed: true,
            checked: Arc::default(),
        })
        .with_media_sizes(sizes);
    let mut input = post_input();
    input.attachments = vec![attachment("static/image", 5, None)];

    service.post(channel_access(), input).await.unwrap();

    let creates = repo.creates.lock().unwrap();
    assert_eq!(
        stored_sizes(&creates[0].input.attachments),
        [("static/image".into(), None, None)]
    );
}
