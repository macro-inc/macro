use super::*;
use crate::domain::fingerprint::MessageFingerprint;
use crate::domain::ids::MessageId;
use crate::domain::sync_core::identity::*;
use proptest::prelude::*;
use std::collections::BTreeMap;

fn digest(n: u32) -> MessageFingerprint {
    MessageFingerprint::new(
        format!("Message-ID: <{n}@example.net>\r\n\r\n").as_bytes(),
        now(),
        n,
    )
}

fn at(folder: &str, uid: u32) -> Locator {
    Locator {
        folder_id: folder.into(),
        uid_validity: UidValidity::new(1),
        uid: Uid::new(uid),
    }
}

fn arrival(folder: &str, uid: u32, n: u32) -> Arrival {
    Arrival {
        locator: at(folder, uid),
        native_message_id: None,
        fingerprint: digest(n),
        sent_draft: None,
    }
}

fn candidate(folder: &str, uid: u32, id: &str, n: u32, state: CandidateState) -> Candidate {
    Candidate {
        locator: at(folder, uid),
        message_id: id.into(),
        fingerprint: digest(n),
        state,
    }
}

/// What the driver reads exactly: candidate messages with a live location.
fn live_of(candidates: &[Candidate]) -> std::collections::BTreeSet<MessageId> {
    candidates
        .iter()
        .filter(|c| matches!(c.state, CandidateState::Live { .. }))
        .map(|c| c.message_id.clone())
        .collect()
}

fn pending(minutes_ago: i64) -> CandidateState {
    CandidateState::PendingVanish {
        since: now() - Duration::minutes(minutes_ago),
    }
}

#[test]
fn draft_then_native_then_pending_match_then_fresh() {
    let mut sent = arrival("sent", 1, 1);
    sent.sent_draft = Some("m:draft".into());
    sent.native_message_id = Some("o:native".into());
    let mut native = arrival("archive", 2, 2);
    native.native_message_id = Some("o:x".into());
    let moved = arrival("archive", 3, 3);
    let new = arrival("archive", 4, 4);
    let candidates = [candidate("inbox", 9, "m:old", 3, pending(2))];
    assert_eq!(
        resolve(
            &[sent, native, moved, new],
            &candidates,
            &live_of(&candidates),
            &Default::default(),
            now()
        ),
        [
            Resolution::Draft("m:draft".into()),
            Resolution::Native("o:x".into()),
            Resolution::Linked {
                message_id: "m:old".into(),
                consumed: at("inbox", 9)
            },
            Resolution::Fresh,
        ]
    );
}

#[test]
fn a_live_location_is_never_merged_into_an_arrival() {
    let candidates = [candidate(
        "inbox",
        9,
        "m:old",
        1,
        CandidateState::Live { fresh_since: None },
    )];
    assert_eq!(
        resolve(
            &[arrival("archive", 1, 1)],
            &candidates,
            &live_of(&candidates),
            &Default::default(),
            now()
        ),
        [Resolution::Fresh]
    );
}

#[test]
fn a_pending_vanish_expires_after_the_window() {
    let candidates = [candidate("inbox", 9, "m:old", 1, pending(11))];
    assert_eq!(
        resolve(
            &[arrival("archive", 1, 1)],
            &candidates,
            &live_of(&candidates),
            &Default::default(),
            now()
        ),
        [Resolution::Fresh]
    );
}

#[test]
fn a_move_placeholder_is_matched_and_consumed() {
    let candidates = [candidate(
        "archive",
        0,
        "m:old",
        1,
        CandidateState::MovePlaceholder { reserved_at: now() },
    )];
    assert_eq!(
        resolve(
            &[arrival("archive", 7, 1)],
            &candidates,
            &live_of(&candidates),
            &Default::default(),
            now()
        ),
        [Resolution::Linked {
            message_id: "m:old".into(),
            consumed: at("archive", 0)
        }]
    );
}

#[test]
fn each_candidate_and_message_is_claimed_once_greatest_key_first() {
    let candidates = [
        candidate("a", 1, "m:first", 1, pending(1)),
        candidate("b", 1, "m:second", 1, pending(1)),
        candidate("c", 1, "m:second", 1, pending(1)),
    ];
    assert_eq!(
        resolve(
            &[arrival("x", 1, 1), arrival("x", 2, 1), arrival("x", 3, 1)],
            &candidates,
            &live_of(&candidates),
            &Default::default(),
            now()
        ),
        [
            Resolution::Linked {
                message_id: "m:second".into(),
                consumed: at("c", 1)
            },
            Resolution::Linked {
                message_id: "m:first".into(),
                consumed: at("a", 1)
            },
            Resolution::Fresh,
        ]
    );
}

#[test]
fn a_vanish_seen_after_its_destination_relinks_the_recent_fresh_arrival() {
    let candidates = [candidate(
        "inbox",
        5,
        "m:fresh",
        1,
        CandidateState::Live {
            fresh_since: Some(now() - Duration::minutes(3)),
        },
    )];
    let vanished = Vanished {
        locator: at("archive", 2),
        message_id: "m:old".into(),
        fingerprint: digest(1),
    };
    assert_eq!(
        relink(
            std::slice::from_ref(&vanished),
            &candidates,
            &live_of(&candidates),
            now()
        ),
        [Relink {
            vanished: at("archive", 2),
            location: at("inbox", 5),
            from_message_id: "m:fresh".into(),
            to_message_id: "m:old".into(),
        }]
    );
    let stale = [candidate(
        "inbox",
        5,
        "m:fresh",
        1,
        CandidateState::Live {
            fresh_since: Some(now() - Duration::minutes(11)),
        },
    )];
    assert!(
        relink(
            std::slice::from_ref(&vanished),
            &stale,
            &live_of(&stale),
            now()
        )
        .is_empty()
    );
    let settled = [candidate(
        "inbox",
        5,
        "m:fresh",
        1,
        CandidateState::Live { fresh_since: None },
    )];
    assert!(relink(&[vanished], &settled, &live_of(&settled), now()).is_empty());
}

#[test]
fn a_vanish_of_a_message_still_live_elsewhere_relinks_nothing() {
    let candidates = [
        candidate(
            "inbox",
            5,
            "m:fresh",
            1,
            CandidateState::Live {
                fresh_since: Some(now()),
            },
        ),
        candidate(
            "other",
            3,
            "m:old",
            1,
            CandidateState::Live { fresh_since: None },
        ),
    ];
    let vanished = Vanished {
        locator: at("archive", 2),
        message_id: "m:old".into(),
        fingerprint: digest(1),
    };
    assert!(relink(&[vanished], &candidates, &live_of(&candidates), now()).is_empty());
}

/// When each half of a move or copy is observed, in passes one minute apart.
#[derive(Debug, Clone)]
struct Event {
    copy: bool,
    vanish_pass: u8,
    arrive_pass: u8,
}

/// The engine's view: locator -> (message id, state, fingerprint number).
type Index = BTreeMap<Locator, (String, CandidateState, u32)>;

fn candidates(index: &Index, n: u32) -> Vec<Candidate> {
    index
        .iter()
        .filter(|(_, (_, _, number))| *number == n)
        .map(|(locator, (id, state, number))| {
            candidate(
                locator.folder_id.as_str(),
                locator.uid.map_or(0, Uid::get),
                id,
                *number,
                *state,
            )
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    /// Moves keep their id whichever half is seen first, as long as both halves
    /// fall inside the window; copies never take the source id.
    #[test]
    fn moves_keep_identity_and_copies_do_not(events in prop::collection::vec(
        (any::<bool>(), 0u8..4, 0u8..4).prop_map(|(copy, vanish_pass, arrive_pass)| Event { copy, vanish_pass, arrive_pass }),
        1..30,
    )) {
        let mut index = Index::new();
        for (n, _) in events.iter().enumerate() {
            let n = u32::try_from(n).unwrap();
            index.insert(at("source", n + 1), (format!("m:original{n}"), CandidateState::Live { fresh_since: None }, n));
        }
        let mut fresh = 0;
        for pass in 0u8..4 {
            let time = now() + Duration::minutes(i64::from(pass));
            // Deletion-showing folders run first within a pass.
            for (n, event) in events.iter().enumerate() {
                let n = u32::try_from(n).unwrap();
                if event.copy || event.vanish_pass != pass {
                    continue;
                }
                let source = at("source", n + 1);
                let (id, _, _) = index.get(&source).unwrap().clone();
                let gone = Vanished { locator: source.clone(), message_id: MessageId::from(id.as_str()), fingerprint: digest(n) };
                let others = candidates(&index, n).into_iter().filter(|c| c.locator != source).collect::<Vec<_>>();
                for relinked in relink(&[gone], &others, &live_of(&others), time) {
                    let entry = index.get_mut(&relinked.location).unwrap();
                    entry.0 = relinked.to_message_id.to_string();
                    entry.1 = CandidateState::Live { fresh_since: None };
                }
                index.insert(source, (id, CandidateState::PendingVanish { since: time }, n));
            }
            for (n, event) in events.iter().enumerate() {
                let n = u32::try_from(n).unwrap();
                if event.arrive_pass != pass {
                    continue;
                }
                let destination = at("destination", n + 1);
                let found = candidates(&index, n);
                let resolution = resolve(&[arrival("destination", n + 1, n)], &found, &live_of(&found), &Default::default(), time).remove(0);
                let id = match resolution {
                    Resolution::Linked { message_id, consumed } => {
                        index.remove(&consumed);
                        message_id
                    }
                    Resolution::Fresh => { fresh += 1; MessageId::from(format!("m:fresh{fresh}").as_str()) }
                    other => panic!("unexpected {other:?}"),
                };
                let fresh_since = id.as_str().starts_with("m:fresh").then_some(time);
                index.insert(destination, (id.to_string(), CandidateState::Live { fresh_since }, n));
            }
        }
        for (n, event) in events.iter().enumerate() {
            let n = u32::try_from(n).unwrap();
            let (id, _, _) = index.get(&at("destination", n + 1)).unwrap();
            if event.copy {
                prop_assert_ne!(id, &format!("m:original{n}"));
            } else {
                prop_assert_eq!(id, &format!("m:original{n}"));
            }
        }
    }
}

#[test]
fn a_reservation_is_claimed_only_in_its_destination_folder() {
    let candidates = [
        candidate(
            "archive",
            0,
            "m:moved",
            1,
            CandidateState::MovePlaceholder { reserved_at: now() },
        ),
        candidate("inbox", 4, "m:moved", 1, pending(1)),
    ];
    let live = live_of(&candidates);
    // An identical delivery elsewhere takes neither the reservation nor the source
    // evidence of the moved message.
    assert_eq!(
        resolve(
            &[arrival("other", 1, 1)],
            &candidates,
            &live,
            &[MessageId::from("m:moved")].into_iter().collect(),
            now()
        ),
        [Resolution::Fresh]
    );
    assert_eq!(
        resolve(
            &[arrival("archive", 9, 1)],
            &candidates,
            &live,
            &Default::default(),
            now()
        ),
        [Resolution::Linked {
            message_id: "m:moved".into(),
            consumed: at("inbox", 4)
        }]
    );
}

#[test]
fn pending_evidence_of_a_message_live_beyond_the_candidate_set_is_not_claimed() {
    // The candidate set holds only the pending row; the exact read says it is live.
    let candidates = [candidate("inbox", 4, "m:copy", 1, pending(1))];
    let live = [MessageId::from("m:copy")].into_iter().collect();
    assert_eq!(
        resolve(
            &[arrival("archive", 1, 1)],
            &candidates,
            &live,
            &Default::default(),
            now()
        ),
        [Resolution::Fresh]
    );
}

#[test]
fn the_newest_of_competing_reservations_in_a_destination_is_claimed_first() {
    let older = CandidateState::MovePlaceholder {
        reserved_at: now() - Duration::hours(2),
    };
    let newer = CandidateState::MovePlaceholder {
        reserved_at: now() - Duration::hours(1),
    };
    // Storage keys sort "m:a" before "m:z"; reservation time must decide instead.
    let candidates = [
        candidate("archive", 0, "m:z", 1, older),
        candidate("archive", 0, "m:a", 1, newer),
    ];
    assert_eq!(
        resolve(
            &[arrival("archive", 1, 1), arrival("archive", 2, 1)],
            &candidates,
            &Default::default(),
            &Default::default(),
            now()
        ),
        [
            Resolution::Linked {
                message_id: "m:a".into(),
                consumed: at("archive", 0)
            },
            Resolution::Linked {
                message_id: "m:z".into(),
                consumed: at("archive", 0)
            },
        ]
    );
}

#[test]
fn reservations_made_in_the_same_microsecond_are_claimed_by_message_id_in_any_order() {
    let same = CandidateState::MovePlaceholder {
        reserved_at: now() - Duration::hours(1),
    };
    let first = [
        candidate("archive", 0, "m:a", 1, same),
        candidate("archive", 0, "m:z", 1, same),
    ];
    let second = [first[1].clone(), first[0].clone()];
    let claimed = |candidates: &[Candidate]| {
        resolve(
            &[arrival("archive", 1, 1)],
            candidates,
            &Default::default(),
            &Default::default(),
            now(),
        )
    };
    // The index read orders ties by message id, newest first; so does the resolver.
    let expected = [Resolution::Linked {
        message_id: "m:z".into(),
        consumed: at("archive", 0),
    }];
    assert_eq!(claimed(&first), expected);
    assert_eq!(claimed(&second), expected);
}

#[test]
fn pending_evidence_of_a_message_reserved_elsewhere_is_not_claimed() {
    // The reservation itself fell outside the candidate set; the exact read finds it.
    let candidates = [candidate("inbox", 4, "m:moved", 1, pending(1))];
    assert_eq!(
        resolve(
            &[arrival("other", 1, 1)],
            &candidates,
            &Default::default(),
            &[MessageId::from("m:moved")].into_iter().collect(),
            now()
        ),
        [Resolution::Fresh]
    );
}
