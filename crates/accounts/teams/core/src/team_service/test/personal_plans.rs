//! Nobody on a team pays for a plan of their own: joining ends it, and a
//! paying team bills the seat instead.

use super::*;

const OWNER: &str = "macro|owner@example.com";
const JOINER: &str = "macro|joiner@example.com";

fn joiner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(JOINER).unwrap().into_owned()
}

fn team(team_id: uuid::Uuid) -> Team {
    Team::new(
        team_id,
        "Personal Plans Team".to_string(),
        "personal-plans-team".to_string(),
        MacroUserIdStr::parse_from_str(OWNER).unwrap().into_owned(),
        false,
        false,
    )
}

/// A team the joiner's accepted invite has just made them a member of. The
/// joiner pays for a plan of their own.
fn joining(team_id: uuid::Uuid, invite_id: uuid::Uuid, paying: bool) -> MockTeamRepository {
    let mut repo = MockTeamRepository::new(Vec::new(), "Personal Plans Team", Default::default())
        .with_team(team(team_id))
        .with_team_members(vec![
            make_team_member(team_id, OWNER, TeamRole::Owner),
            make_team_member(team_id, JOINER, TeamRole::Member),
        ]);
    repo.team_payment_status = paying;
    repo.team_subscription_id = paying.then(|| "sub_team".parse().unwrap());
    repo.stripe_customer_id = Some("cus_joiner".parse().unwrap());
    repo.accepted_invite = Some(make_accepted_invite(team_id, invite_id, &joiner()));
    repo
}

/// The joiner's own Pro plan.
fn paying_for_pro() -> MockCustomerRepository {
    MockCustomerRepository {
        subscription_id: "sub_team".parse().unwrap(),
        personal_subscriptions: Arc::new(Mutex::new(vec!["sub_personal".parse().unwrap()])),
        ..Default::default()
    }
}

fn service(
    repo: MockTeamRepository,
    customer: MockCustomerRepository,
    roles: MockUserRolesAndPermissionsService,
    channels: RecordingChannelService,
) -> TeamServiceImpl<
    MockTeamRepository,
    MockCustomerRepository,
    RecordingChannelService,
    MockUserRolesAndPermissionsService,
    MockNotificationIngress,
    NoOpCrmEnqueuer,
    NoOpTeamCrmSettingsRepository,
> {
    TeamServiceImpl::new(
        repo,
        customer,
        channels,
        roles,
        Arc::new(MockNotificationIngress::new(HashSet::new())),
        NoOpCrmEnqueuer,
        NoOpTeamCrmSettingsRepository,
    )
}

#[tokio::test]
async fn joining_a_paying_team_bills_the_seat_and_ends_the_personal_plan() {
    let team_id = uuid::Uuid::from_u128(9101);
    let invite_id = uuid::Uuid::from_u128(91010);
    let customer = paying_for_pro();
    let increments = customer.increment_calls.clone();
    let ended = customer.ended_personal_calls.clone();
    let personal = customer.personal_subscriptions.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let service = service(
        joining(team_id, invite_id, true),
        customer,
        roles,
        RecordingChannelService::default(),
    );

    let member = service.join_team(&invite_id, &joiner()).await.unwrap();

    assert_eq!(member.plan, SeatPlan::Premium);
    assert_eq!(
        *increments.lock().unwrap(),
        vec![("sub_team".to_string(), 1)]
    );
    assert_eq!(*ended.lock().unwrap(), vec!["cus_joiner".to_string()]);
    assert!(personal.lock().unwrap().is_empty());
    assert_eq!(
        *upserts.lock().unwrap(),
        vec![(
            JOINER.to_string(),
            team_member_roles_to_add(SeatPlan::Premium)
        )]
    );
}

#[tokio::test]
async fn joining_a_free_team_ends_the_personal_plan_without_a_seat() {
    let team_id = uuid::Uuid::from_u128(9102);
    let invite_id = uuid::Uuid::from_u128(91020);
    let mut repo = joining(team_id, invite_id, false);
    // The owner has no subscription of their own to link, so the team stays free.
    repo.stripe_customer_id = Some("cus_joiner".parse().unwrap());
    let customer = MockCustomerRepository {
        no_active_subscription: true,
        ..paying_for_pro()
    };
    let increments = customer.increment_calls.clone();
    let ended = customer.ended_personal_calls.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let service = service(repo, customer, roles, RecordingChannelService::default());

    service.join_team(&invite_id, &joiner()).await.unwrap();

    assert!(increments.lock().unwrap().is_empty());
    assert!(upserts.lock().unwrap().is_empty());
    assert_eq!(*ended.lock().unwrap(), vec!["cus_joiner".to_string()]);
}

#[tokio::test]
async fn a_personal_plan_that_cannot_end_undoes_the_join() {
    let team_id = uuid::Uuid::from_u128(9103);
    let invite_id = uuid::Uuid::from_u128(91030);
    let repo = joining(team_id, invite_id, true);
    let rollbacks = repo.rollback_accept_calls.clone();
    let notifications = repo.join_notifications.clone();
    let customer = MockCustomerRepository {
        fail_end_personal: true,
        ..paying_for_pro()
    };
    let increments = customer.increment_calls.clone();
    let decrements = customer.decrement_calls.clone();
    let roles = MockUserRolesAndPermissionsService::default();
    let removals = roles.remove_calls.clone();
    let channels = RecordingChannelService::default();
    let channel_leaves = channels.leave_calls.clone();
    let service = service(repo, customer, roles, channels);

    let error = service.join_team(&invite_id, &joiner()).await.unwrap_err();

    assert!(matches!(error, JoinTeamError::CustomerError(_)));
    assert_eq!(
        *increments.lock().unwrap(),
        vec![("sub_team".to_string(), 1)]
    );
    assert_eq!(
        *decrements.lock().unwrap(),
        vec![("sub_team".to_string(), 1)]
    );
    assert_eq!(
        *removals.lock().unwrap(),
        // The guard was released before the plan failed to end, so every
        // team role the joiner did not hold before goes.
        vec![(JOINER.to_string(), team_member_roles_to_remove())]
    );
    assert_eq!(*rollbacks.lock().unwrap(), 1);
    assert!(notifications.lock().unwrap().is_empty());
    // The plan ends last, so the channels joined before it are left again.
    assert_eq!(
        *channel_leaves.lock().unwrap(),
        vec![(team_id, JOINER.to_string())]
    );
}

#[tokio::test]
async fn a_failed_admission_cannot_undo_a_later_rejoin() {
    let invite = uuid::Uuid::now_v7();
    let mut repo = joining(uuid::Uuid::now_v7(), invite, true);
    repo.admission_replaced = true;
    let rollbacks = repo.rollback_accept_calls.clone();
    let customer = MockCustomerRepository {
        fail_end_personal: true,
        ..paying_for_pro()
    };
    let decrements = customer.decrement_calls.clone();
    let channels = RecordingChannelService::default();
    let leaves = channels.leave_calls.clone();
    let service = service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
        channels,
    );

    service.join_team(&invite, &joiner()).await.unwrap_err();

    assert_eq!(*rollbacks.lock().unwrap(), 0);
    assert!(leaves.lock().unwrap().is_empty());
    assert!(decrements.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_outbox_failure_rolls_back_before_ending_the_personal_plan() {
    let team_id = uuid::Uuid::from_u128(9106);
    let invite_id = uuid::Uuid::from_u128(91060);
    let mut repo = joining(team_id, invite_id, true);
    repo.fail_join_notification_record = true;
    let rollbacks = repo.rollback_accept_calls.clone();
    let customer = paying_for_pro();
    let personal = customer.personal_subscriptions.clone();
    let service = service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
        RecordingChannelService::default(),
    );

    service.join_team(&invite_id, &joiner()).await.unwrap_err();

    assert_eq!(*rollbacks.lock().unwrap(), 1);
    assert_eq!(
        *personal.lock().unwrap(),
        vec!["sub_personal".parse::<stripe::SubscriptionId>().unwrap()]
    );
}

#[tokio::test]
async fn a_removal_lock_timeout_keeps_the_join_pending_after_the_personal_plan_ends() {
    let invite = uuid::Uuid::now_v7();
    let repo = joining(uuid::Uuid::now_v7(), invite, true);
    let rollbacks = repo.rollback_accept_calls.clone();
    let notifications = repo.join_notifications.clone();
    let mut customer = paying_for_pro();
    customer.fail_lock_after_personal_end = true;
    let service = service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
        RecordingChannelService::default(),
    );

    service.join_team(&invite, &joiner()).await.unwrap();

    assert_eq!(*rollbacks.lock().unwrap(), 0);
    assert!(!notifications.lock().unwrap()[0].confirmed);
}

#[tokio::test]
async fn an_outbox_confirmation_failure_keeps_the_admitted_membership_and_pending_record() {
    let team_id = uuid::Uuid::from_u128(9107);
    let invite_id = uuid::Uuid::from_u128(91070);
    let mut repo = joining(team_id, invite_id, true);
    repo.fail_join_notification_confirmation = true;
    let rollbacks = repo.rollback_accept_calls.clone();
    let notifications = repo.join_notifications.clone();
    let customer = paying_for_pro();
    let personal = customer.personal_subscriptions.clone();
    let service = service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
        RecordingChannelService::default(),
    );

    service.join_team(&invite_id, &joiner()).await.unwrap();

    assert_eq!(*rollbacks.lock().unwrap(), 0);
    assert!(personal.lock().unwrap().is_empty());
    let notifications = notifications.lock().unwrap();
    assert_eq!(notifications.len(), 1);
    assert!(!notifications[0].confirmed);
}

#[tokio::test]
async fn a_lost_database_reply_after_confirmation_does_not_undo_the_join() {
    let team_id = uuid::Uuid::from_u128(9109);
    let invite_id = uuid::Uuid::from_u128(91090);
    let mut repo = joining(team_id, invite_id, true);
    repo.stripe_customer_id = None;
    repo.lose_join_notification_confirmation_reply = true;
    let rollbacks = repo.rollback_accept_calls.clone();
    let notifications = repo.join_notifications.clone();
    let service = service(
        repo,
        MockCustomerRepository::default(),
        MockUserRolesAndPermissionsService::default(),
        RecordingChannelService::default(),
    );

    service.join_team(&invite_id, &joiner()).await.unwrap();

    assert_eq!(*rollbacks.lock().unwrap(), 0);
    let notifications = notifications.lock().unwrap();
    assert_eq!(notifications.len(), 1);
    assert!(notifications[0].confirmed);
}

#[tokio::test]
async fn the_relay_waits_for_explicit_confirmation_and_keeps_the_id_on_retry() {
    use crate::join_notification::{LeasedTeamJoinNotification, TeamJoinNotification};

    let team_id = uuid::Uuid::from_u128(9108);
    let invite_id = uuid::Uuid::from_u128(91080);
    let repo = joining(team_id, invite_id, true);
    let join = TeamJoinNotification {
        id: uuid::Uuid::from_u128(91081),
        team_id,
        member_id: joiner(),
        method: TeamMemberJoinMethod::DomainAutoJoin,
        confirmed: false,
        traceparent: None,
    };
    repo.record_member_join(&join).await.unwrap();
    let customer = paying_for_pro();
    let personal = customer.personal_subscriptions.clone();
    let billing_changes = customer.ended_personal_calls.clone();
    let make_claim = |join: TeamJoinNotification| LeasedTeamJoinNotification {
        join,
        lease_id: uuid::Uuid::from_u128(91082),
        created_at: chrono::Utc::now(),
    };
    let mut service = service(
        repo.clone(),
        customer,
        MockUserRolesAndPermissionsService::default(),
        RecordingChannelService::default(),
    );
    let ingress = Arc::new(MockNotificationIngress::new(HashSet::from([0])));
    service.notification_ingress = ingress.clone();

    service
        .deliver_join_notification(make_claim(join.clone()))
        .await
        .unwrap();
    assert_eq!(personal.lock().unwrap().len(), 1);
    assert!(ingress.recorded_requests.lock().unwrap().is_empty());

    // An unrelated later cancellation must leave the notification held.
    personal.lock().unwrap().clear();
    service
        .deliver_join_notification(make_claim(join.clone()))
        .await
        .unwrap();
    assert!(ingress.recorded_requests.lock().unwrap().is_empty());

    // A failed queue handoff leaves the same confirmed notification to retry.
    repo.confirm_member_join(join.id).await.unwrap();
    let ready = repo.join_notifications.lock().unwrap()[0].clone();
    assert!(
        service
            .deliver_join_notification(make_claim(ready))
            .await
            .is_err()
    );
    let retry = repo.join_notifications.lock().unwrap()[0].clone();
    assert!(retry.confirmed);

    service
        .deliver_join_notification(make_claim(retry))
        .await
        .unwrap();
    assert!(billing_changes.lock().unwrap().is_empty());
    assert!(repo.join_notifications.lock().unwrap().is_empty());
    let sent = ingress.recorded_requests.lock().unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0]["uuid_to_write"], sent[1]["uuid_to_write"]);
}

#[tokio::test]
async fn undoing_a_join_keeps_the_roles_the_member_already_held() {
    let team_id = uuid::Uuid::from_u128(9104);
    let invite_id = uuid::Uuid::from_u128(91040);
    let channels = RecordingChannelService {
        fail_auto_join: true,
        ..Default::default()
    };
    // The personal Pro plan granted Pro; the team seat adds only the team
    // subscriber role.
    let roles = MockUserRolesAndPermissionsService::default();
    roles.roles.lock().unwrap().insert(SeatPlan::Premium.role());
    let removals = roles.remove_calls.clone();
    let service = service(
        joining(team_id, invite_id, true),
        paying_for_pro(),
        roles,
        channels,
    );

    service.join_team(&invite_id, &joiner()).await.unwrap_err();

    assert_eq!(
        *removals.lock().unwrap(),
        vec![(
            JOINER.to_string(),
            vec![
                RoleId::TeamSubscriber,
                SeatPlan::Business.role(),
                SeatPlan::Max.role()
            ]
        )]
    );
}

#[tokio::test(start_paused = true)]
async fn a_join_waits_for_the_team_billing_guard_before_adding_the_member() {
    let team_id = uuid::Uuid::from_u128(9105);
    let mut repo = MockTeamRepository::new(Vec::new(), "Personal Plans Team", Default::default())
        .with_team(team(team_id));
    repo.team_id_for_domain = Some(team_id);
    repo.add_user_to_team_result = Some(make_team_member(team_id, JOINER, TeamRole::Member));
    let adds = repo.add_user_to_team_calls.clone();
    let customer = MockCustomerRepository::default();
    // The team is starting to pay and is billing every member.
    let activation = customer.billing_lock.clone().lock_owned().await;
    let service = service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
        RecordingChannelService::default(),
    );

    let waited = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        service.try_join_team_by_domain(&joiner()),
    )
    .await;

    assert!(waited.is_err(), "the join must wait for the billing guard");
    assert_eq!(*adds.lock().unwrap(), 0);
    drop(activation);
    service.try_join_team_by_domain(&joiner()).await.unwrap();
    assert_eq!(*adds.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_personal_revoke_stamps_the_paying_team_seat_again() {
    let team_id = uuid::Uuid::from_u128(9106);
    let mut repo = joining(team_id, uuid::Uuid::from_u128(91060), true);
    repo.user_teams = vec![team(team_id)];
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let service = service(
        repo,
        MockCustomerRepository::default(),
        roles,
        RecordingChannelService::default(),
    );

    service.restore_member_seat_roles(&joiner()).await.unwrap();

    assert_eq!(
        *upserts.lock().unwrap(),
        vec![(
            JOINER.to_string(),
            team_member_roles_to_add(SeatPlan::Premium)
        )]
    );
}

#[tokio::test]
async fn a_personal_revoke_on_a_free_team_stamps_nothing() {
    let team_id = uuid::Uuid::from_u128(9107);
    let mut repo = joining(team_id, uuid::Uuid::from_u128(91070), false);
    repo.user_teams = vec![team(team_id)];
    let roles = MockUserRolesAndPermissionsService::default();
    let upserts = roles.upsert_calls.clone();
    let service = service(
        repo,
        MockCustomerRepository::default(),
        roles,
        RecordingChannelService::default(),
    );

    service.restore_member_seat_roles(&joiner()).await.unwrap();

    assert!(upserts.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_team_that_starts_paying_ends_its_members_personal_plans() {
    let team_id = uuid::Uuid::from_u128(9108);
    let mut repo = free_team_upgrading(team_id);
    repo.stripe_customer_id = Some("cus_member".parse().unwrap());
    let customer = MockCustomerRepository::billing([(SeatPlan::Premium, 1)]);
    let ended = customer.ended_personal_calls.clone();
    let service = build_member_plan_service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
    );

    service
        .restore_permissions_for_team_members(&TeamId::from_uuid(team_id), Some(activation_start()))
        .await
        .unwrap();

    // The two members; never the owner, whose subscription is the team's,
    // nor the agent teammate, whose seat is included.
    assert_eq!(
        *ended.lock().unwrap(),
        vec!["cus_member".to_string(), "cus_member".to_string()]
    );
}

#[tokio::test]
async fn a_payment_restored_after_the_start_ends_no_plans() {
    let team_id = uuid::Uuid::from_u128(9109);
    let mut repo = free_team_upgrading(team_id);
    repo.stripe_customer_id = Some("cus_member".parse().unwrap());
    let customer = MockCustomerRepository::billing([(SeatPlan::Premium, 3)]);
    let ended = customer.ended_personal_calls.clone();
    let service = build_member_plan_service(
        repo,
        customer,
        MockUserRolesAndPermissionsService::default(),
    );

    service
        .restore_permissions_for_team_members(&TeamId::from_uuid(team_id), None)
        .await
        .unwrap();

    assert!(ended.lock().unwrap().is_empty());
}
