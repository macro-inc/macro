use super::*;

#[tokio::test]
async fn capture_keeps_verb_only_with_its_correlation() {
    let id = Uuid::now_v7();
    let child = scope_with_verb(Some(id), Some(AgentVerb::Edited), async {
        tokio::spawn(capture(async { (current(), current_verb()) })).await
    })
    .await;
    assert_eq!(child.unwrap(), (Some(id), Some(AgentVerb::Edited)));
    assert_eq!(current_verb(), None);
    scope_with_verb(Some(id), Some(AgentVerb::Edited), async {
        scope(None, async { assert_eq!(current_verb(), None) }).await;
        scope(Some(Uuid::now_v7()), async {
            assert_eq!(current_verb(), None)
        })
        .await;
        scope(Some(id), async {
            assert_eq!(current_verb(), Some(AgentVerb::Edited))
        })
        .await;
    })
    .await;
}

#[tokio::test]
async fn a_scoped_request_changes_no_sharing() {
    assert_eq!(refuse_sharing(true), Ok(()));
    for scope in [SessionScope::Generation, SessionScope::NoSend] {
        let scoped = Attribution {
            scope: Some(scope),
            ..Attribution::default()
        };
        scope_attribution(scoped, async {
            assert_eq!(refuse_sharing(true), Err(SharingRefused), "{scope:?}");
            assert_eq!(refuse_sharing(false), Ok(()), "{scope:?}");
        })
        .await;
    }
}

/// A scoped run never has a server fetch a URL it names: the fetch would
/// carry what the URL holds to a host it chooses.
#[tokio::test]
async fn a_scoped_request_fetches_no_url() {
    assert!(may_fetch_urls());
    let program = Attribution {
        program: true,
        ..Attribution::default()
    };
    scope_attribution(program, async { assert!(may_fetch_urls()) }).await;
    for scope in [
        SessionScope::Generation,
        SessionScope::NoSend,
        SessionScope::DryRun,
        SessionScope::ArtifactView,
        SessionScope::ArtifactUse,
    ] {
        let scoped = Attribution {
            scope: Some(scope),
            ..Attribution::default()
        };
        scope_attribution(scoped, async {
            assert!(!may_fetch_urls(), "{scope:?}");
        })
        .await;
    }
}

#[tokio::test]
async fn a_refusal_is_recorded_with_the_request_that_made_it() {
    let no_send = Attribution {
        scope: Some(SessionScope::NoSend),
        ..Attribution::default()
    };
    assert!(may_share());
    let ((), refused) = recording_sharing_refusals(async {}).await;
    assert!(!refused);
    let (allowed, refused) = recording_sharing_refusals(async { refuse_sharing(true) }).await;
    assert_eq!((allowed, refused), (Ok(()), false));

    let ((), refused) = scope_attribution(no_send, async {
        assert!(!may_share());
        recording_sharing_refusals(async {
            // A refusal in a captured task is the request's too.
            let child = tokio::spawn(capture(async { refuse_sharing(true) }));
            assert_eq!(child.await.unwrap(), Err(SharingRefused));
        })
        .await
    })
    .await;
    assert!(refused);

    let (outcome, refused) = scope_attribution(no_send, async {
        recording_sharing_refusals(async { refuse_sharing(false) }).await
    })
    .await;
    assert_eq!((outcome, refused), (Ok(()), false));
    // Outside a recording request a refusal still refuses.
    scope_attribution(no_send, async {
        assert_eq!(refuse_sharing(true), Err(SharingRefused));
    })
    .await;
}

#[tokio::test]
async fn work_is_a_programs_inside_as_program_or_with_a_correlation() {
    assert!(!by_program());
    assert!(as_program(async { by_program() }).await);
    assert!(scope(Some(Uuid::now_v7()), async { by_program() }).await);
    let routine = Uuid::now_v7();
    let kept = scope_attribution(
        Attribution {
            routine_id: Some(routine),
            ..Attribution::default()
        },
        as_program(async { (by_program(), current_routine()) }),
    )
    .await;
    assert_eq!(kept, (true, Some(routine)));
    assert!(!by_program());
}

#[tokio::test]
async fn private_filing_is_set_only_inside_and_follows_captured_tasks() {
    assert!(!files_privately());
    let (inside, child) = filing_privately(async {
        let child = tokio::spawn(capture(async { files_privately() }));
        (files_privately(), child.await.unwrap())
    })
    .await;
    assert!(inside);
    assert!(child);
    assert!(!files_privately());
    let uncaptured = filing_privately(async { tokio::spawn(async { files_privately() }).await })
        .await
        .unwrap();
    assert!(!uncaptured);
}
