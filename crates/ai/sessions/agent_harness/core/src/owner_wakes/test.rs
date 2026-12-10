use std::collections::HashMap;

use agent_runtime_protocol_core::action::AgentActionId;
use agent_runtime_protocol_core::notification::{
    DecisionOutcome, DecisionVia, ImportPlan, Notification, NotificationEvent, ReviewOutcome,
    ReviewSettlement,
};
use agent_session_core::action_history::RecordedTurn;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;

use super::*;

const CARD: &str =
    "Connect it below.\n\n<m-connect-app>{\"appSlug\":\"google_sheets\"}</m-connect-app>";

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).expect("a valid user id")
}

fn owner() -> MacroUserIdStr<'static> {
    user("owner@example.com")
}

fn other() -> MacroUserIdStr<'static> {
    user("other@example.com")
}

/// A turn someone (or, with `None`, a bot) prompted, ending with `reply`.
fn prompted(actor: Option<MacroUserIdStr<'static>>, reply: &str) -> RecordedTurn {
    RecordedTurn {
        action: AgentActionId::mint(),
        actor,
        system: false,
        notifications: Vec::new(),
        last_text: Some(reply.into()),
    }
}

/// A system turn woken by `notifications`, ending with `reply`.
fn woken(notifications: Vec<Notification>, reply: &str) -> RecordedTurn {
    RecordedTurn {
        action: AgentActionId::mint(),
        actor: None,
        system: true,
        notifications,
        last_text: Some(reply.into()),
    }
}

fn notification(event: NotificationEvent) -> Notification {
    Notification {
        id: macro_uuid::generate_uuid_v7(),
        created_at: "2026-12-03T00:00:00Z".into(),
        event,
    }
}

fn connected(app: &str) -> Notification {
    notification(NotificationEvent::AppConnected {
        app_slug: app.into(),
        app: "Google Sheets".into(),
    })
}

fn outcome(by: &MacroUserIdStr<'static>) -> ReviewOutcome {
    ReviewOutcome {
        outcome: DecisionOutcome::Approved,
        by: by.to_string(),
        via: DecisionVia::Card,
        items: Vec::new(),
    }
}

/// `by` approved `review`, and the actions it started are done.
fn decided(review: Uuid, by: &MacroUserIdStr<'static>) -> Vec<Notification> {
    vec![
        notification(NotificationEvent::ReviewDecided {
            review,
            outcome: outcome(by),
        }),
        notification(NotificationEvent::ReviewSettled {
            review,
            settlement: ReviewSettlement::Actions(outcome(by)),
        }),
    ]
}

fn planned(review: Uuid) -> Notification {
    notification(NotificationEvent::ImportPlanned {
        review,
        plan: ImportPlan {
            source: Default::default(),
            copy: 1,
            task_lists: 0,
            skipped: 0,
            by_hand: 0,
        },
    })
}

fn origin(raised_in: &RecordedTurn) -> ReviewOrigin {
    ReviewOrigin {
        raised_in: Some(raised_in.action),
        decided_by: None,
        acting_user: owner(),
    }
}

/// The wake's authority when the latest turn's prompter is what the log
/// says it is.
fn authority(
    turns: &[RecordedTurn],
    wake: &[Notification],
    origins: &HashMap<Uuid, ReviewOrigin>,
) -> Authority {
    let latest_for_owner = turns
        .last()
        .is_some_and(|turn| !turn.system && turn.actor == Some(owner()));
    wake_authority(turns, latest_for_owner, wake, &owner(), origins)
}

/// The reported sequence: the owner's turn offers a connect card, the owner
/// asks twice more (the second drafts an email), approves the draft on its
/// card, and only then connects the app. Both wakes act for the owner.
#[test]
fn a_connect_after_the_owner_approved_a_draft_acts_for_the_owner() {
    let review = Uuid::now_v7();
    let card = prompted(Some(owner()), CARD);
    let asked = prompted(Some(owner()), "That page has no owner yet.");
    let drafted = prompted(Some(owner()), "Here is the draft.");
    let origins = HashMap::from([(review, origin(&drafted))]);
    let mut turns = vec![card, asked, drafted];
    let approved = authority(&turns, &decided(review, &owner()), &origins);
    assert!(approved.for_owner, "{approved:?}");
    turns.push(woken(decided(review, &owner()), "Sent."));
    let connect = authority(&turns, &[connected("google_sheets")], &origins);
    assert!(connect.for_owner, "{connect:?}");
    assert_eq!(connect.passed_over, 0, "the approval acted for the owner");
}

/// A review turn that cannot be traced (its review predates tracing, or was
/// presented outside a program) is still the owner's click: it is passed
/// over, and the card before it still counts.
#[test]
fn an_untraced_review_by_the_owner_is_passed_over() {
    let review = Uuid::now_v7();
    let turns = vec![
        prompted(Some(owner()), CARD),
        woken(decided(review, &owner()), "Sent."),
    ];
    let connect = authority(&turns, &[connected("google_sheets")], &HashMap::new());
    assert!(connect.for_owner, "{connect:?}");
    assert_eq!(connect.passed_over, 1);
}

/// A card offered by a turn that only acted for nobody does not count, even
/// when the owner's click woke that turn.
#[test]
fn a_card_from_a_passed_over_turn_acts_for_nobody() {
    let review = Uuid::now_v7();
    let turns = vec![
        prompted(Some(owner()), "Hello."),
        woken(decided(review, &owner()), CARD),
    ];
    let connect = authority(&turns, &[connected("google_sheets")], &HashMap::new());
    assert!(!connect.for_owner);
    assert_eq!(connect.reason, "not_raised_by_owner");
}

/// A card offered by a wake that acted for the owner counts: connecting
/// Jira from the card the Confluence continuation offered continues the
/// owner's work.
#[test]
fn a_card_from_a_wake_that_acted_for_the_owner_counts() {
    let confluence = "<m-connect-app>{\"appSlug\":\"confluence\"}</m-connect-app>";
    let jira = "<m-connect-app>{\"appSlug\":\"jira\"}</m-connect-app>";
    let turns = vec![
        prompted(Some(owner()), confluence),
        woken(vec![connected("confluence")], jira),
    ];
    let connect = authority(&turns, &[connected("jira")], &HashMap::new());
    assert!(connect.for_owner, "{connect:?}");
}

#[test]
fn a_draft_the_owner_asked_for_and_approved_acts_for_the_owner() {
    let review = Uuid::now_v7();
    let drafted = prompted(Some(owner()), "Here is the draft.");
    let origins = HashMap::from([(review, origin(&drafted))]);
    let approved = authority(&[drafted], &decided(review, &owner()), &origins);
    assert!(approved.for_owner, "{approved:?}");
}

#[test]
fn an_import_planned_for_the_owner_acts_for_the_owner() {
    let review = Uuid::now_v7();
    let asked = prompted(Some(owner()), "Planning the import.");
    let origins = HashMap::from([(review, origin(&asked))]);
    let ready = authority(std::slice::from_ref(&asked), &[planned(review)], &origins);
    assert!(ready.for_owner, "{ready:?}");
    // Someone else's workspace: not the owner's plan.
    let theirs = HashMap::from([(
        review,
        ReviewOrigin {
            acting_user: other(),
            ..origin(&asked)
        },
    )]);
    let refused = authority(&[asked], &[planned(review)], &theirs);
    assert!(!refused.for_owner);
    assert_eq!(refused.reason, "not_owner_caused");
}

/// A settled import names nobody: it is the owner's only when its review's
/// decision was theirs.
#[test]
fn a_settled_import_follows_its_reviews_decision() {
    let review = Uuid::now_v7();
    let asked = prompted(Some(owner()), "Planning the import.");
    let settled = notification(NotificationEvent::ReviewSettled {
        review,
        settlement: ReviewSettlement::Import {
            import: serde_json::from_value(serde_json::json!({
                "outcome": "completed",
                "imported": 0, "planned": 0, "documents": 0, "databases": 0,
                "databaseRows": 0, "taskLists": 0, "taskRows": 0, "skipped": 0,
                "notWritten": 0, "sharedWithTeam": 0, "alreadyInMacro": 0,
                "waitingOnTeammates": 0, "failures": [], "handItems": []
            }))
            .expect("a settlement"),
        },
    });
    for (decided_by, for_owner) in [(owner(), true), (other(), false)] {
        let origins = HashMap::from([(
            review,
            ReviewOrigin {
                decided_by: Some(decided_by.to_string()),
                ..origin(&asked)
            },
        )]);
        let wake = authority(
            std::slice::from_ref(&asked),
            std::slice::from_ref(&settled),
            &origins,
        );
        assert_eq!(wake.for_owner, for_owner, "{wake:?}");
    }
}

#[test]
fn a_review_someone_else_decided_acts_for_nobody() {
    let review = Uuid::now_v7();
    let drafted = prompted(Some(owner()), "Here is the draft.");
    let origins = HashMap::from([(review, origin(&drafted))]);
    let mut turns = vec![prompted(Some(owner()), CARD), drafted];
    let approved = authority(&turns, &decided(review, &other()), &origins);
    assert!(!approved.for_owner);
    assert_eq!(approved.reason, "not_owner_caused");
    // Nor is that decision's turn passed over on the way to a card.
    turns.push(woken(decided(review, &other()), "Sent."));
    let connect = authority(&turns, &[connected("google_sheets")], &origins);
    assert!(!connect.for_owner);
    assert_eq!(connect.reason, "system_turn");
}

#[test]
fn another_system_event_between_the_card_and_the_connect_acts_for_nobody() {
    let turns = vec![
        prompted(Some(owner()), CARD),
        woken(vec![planned(Uuid::now_v7())], "Planned."),
        prompted(Some(owner()), "and now?"),
    ];
    let connect = authority(&turns, &[connected("google_sheets")], &HashMap::new());
    assert!(!connect.for_owner);
    assert_eq!(connect.reason, "system_turn");
}

#[test]
fn a_card_or_draft_from_someone_elses_or_a_bots_turn_acts_for_nobody() {
    for actor in [Some(other()), None] {
        let review = Uuid::now_v7();
        let theirs = prompted(actor, CARD);
        let origins = HashMap::from([(review, origin(&theirs))]);
        let turns = vec![theirs, prompted(Some(owner()), "thanks")];
        let connect = authority(&turns, &[connected("google_sheets")], &origins);
        assert!(!connect.for_owner);
        assert_eq!(connect.reason, "not_raised_by_owner");
        let approved = authority(&turns, &decided(review, &owner()), &origins);
        assert!(!approved.for_owner);
    }
}

#[test]
fn someone_elses_turn_after_the_owners_card_acts_for_nobody() {
    let review = Uuid::now_v7();
    let turns = vec![
        prompted(Some(owner()), CARD),
        prompted(Some(other()), "Here are the spaces."),
        woken(decided(review, &owner()), "Sent."),
    ];
    let connect = authority(&turns, &[connected("google_sheets")], &HashMap::new());
    assert!(!connect.for_owner);
    assert_eq!(connect.reason, "other_prompter");
}

/// A review that cannot be traced to a turn grants nothing.
#[test]
fn an_untraced_review_acts_for_nobody() {
    let review = Uuid::now_v7();
    let drafted = prompted(Some(owner()), "Here is the draft.");
    let approved = authority(&[drafted], &decided(review, &owner()), &HashMap::new());
    assert!(!approved.for_owner);
    assert_eq!(approved.reason, "not_raised_by_owner");
}

#[test]
fn may_act_for_owner_needs_events() {
    assert!(!may_act_for_owner(&[]));
    assert!(may_act_for_owner(&[connected("jira")]));
}

#[test]
fn subagent_finished_acts_for_owner_unless_other_prompter_intervened() {
    let finished = notification(NotificationEvent::SubagentFinished {
        run_id: Uuid::now_v7(),
        finished: agent_runtime_protocol_core::notification::SubagentFinished {
            title: "Draft memo".into(),
            status: "completed".into(),
            summary: "Done.".into(),
            model: "auto".into(),
        },
    });
    assert!(may_act_for_owner(std::slice::from_ref(&finished)));

    let owner_turns = vec![
        prompted(Some(owner()), "Kicked off background memo."),
        prompted(Some(owner()), "Quick follow-up question."),
    ];
    let allowed = authority(
        &owner_turns,
        std::slice::from_ref(&finished),
        &HashMap::new(),
    );
    assert!(allowed.for_owner);

    let broken_turns = vec![
        prompted(Some(owner()), "Kicked off background memo."),
        prompted(Some(other()), "Someone else chimed in."),
    ];
    let denied = authority(&broken_turns, &[finished], &HashMap::new());
    assert!(!denied.for_owner);
    assert_eq!(denied.reason, "other_prompter");
}
