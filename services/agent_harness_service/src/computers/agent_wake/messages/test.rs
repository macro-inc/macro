use std::sync::{Arc, Mutex};

use hosted_runtimes::domain::operator::AgentWake;
use hosted_runtimes::domain::service::ComputerError;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::{
    MessageWake, MessageWakes, PgTeammateAudience, PostedMessage, TeammateAudience,
    wake_for_message,
};
use crate::computers::agent_wake::{AgentWaker, CoalescedWaker, WakeCause};

const PERSON: &str = "macro|person@example.com";
const ADA: &str = "macro|ada@example.com";
const BEA: &str = "macro|bea@example.com";
const CAL: &str = "macro|cal@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(id.to_owned()).unwrap()
}

/// Records whom it woke; fails its first `failures` calls.
#[derive(Default)]
struct FakeWaker {
    woken: Mutex<Vec<String>>,
    failures: Mutex<u32>,
}

impl AgentWaker for FakeWaker {
    async fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<AgentWake, ComputerError> {
        {
            let mut failures = self.failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                return Err(ComputerError::Internal(rootcause::report!(
                    "database restarting"
                )));
            }
        }
        self.woken.lock().unwrap().push(agent.as_ref().to_owned());
        Ok(AgentWake::Woken)
    }
}

/// Answers the same teammates for every message, counting lookups; fails
/// its first `failures` lookups.
#[derive(Default)]
struct FakeAudience {
    teammates: Vec<(MacroUserIdStr<'static>, WakeCause)>,
    lookups: Mutex<u32>,
    failures: Mutex<u32>,
}

impl TeammateAudience for FakeAudience {
    async fn teammates_to_wake(
        &self,
        _: &PostedMessage,
    ) -> anyhow::Result<Vec<(MacroUserIdStr<'static>, WakeCause)>> {
        *self.lookups.lock().unwrap() += 1;
        {
            let mut failures = self.failures.lock().unwrap();
            if *failures > 0 {
                *failures -= 1;
                anyhow::bail!("database restarting");
            }
        }
        Ok(self.teammates.clone())
    }
}

fn channel_message(channel: Uuid) -> PostedMessage {
    PostedMessage {
        channel: Some(channel),
        thread: None,
        sender: PERSON.to_owned(),
        mentioned: Vec::new(),
    }
}

#[tokio::test]
async fn each_message_wakes_each_teammate_it_is_for() {
    let waker = Arc::new(FakeWaker::default());
    let wakes = MessageWakes::new(Arc::new(CoalescedWaker::new(Arc::clone(&waker))));
    let audience = FakeAudience {
        teammates: vec![
            (user(ADA), WakeCause::ChannelMessage),
            (user(BEA), WakeCause::Mention),
        ],
        ..FakeAudience::default()
    };
    let message = channel_message(Uuid::now_v7());
    let shutdown = CancellationToken::new();
    wake_for_message(&audience, &wakes, &message, &shutdown).await;
    wakes.settled().await;
    let mut woken = waker.woken.lock().unwrap().clone();
    woken.sort();
    assert_eq!(woken, vec![ADA.to_owned(), BEA.to_owned()]);
    // A later message asks again: the computer may have hibernated since.
    wake_for_message(&audience, &wakes, &message, &shutdown).await;
    wakes.settled().await;
    assert_eq!(*audience.lookups.lock().unwrap(), 2);
    assert_eq!(waker.woken.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn a_wake_that_fails_is_tried_again() {
    let waker = Arc::new(FakeWaker {
        failures: Mutex::new(1),
        ..FakeWaker::default()
    });
    let wakes = MessageWakes::new(Arc::new(CoalescedWaker::new(Arc::clone(&waker))));
    let audience = FakeAudience {
        teammates: vec![(user(ADA), WakeCause::Mention)],
        ..FakeAudience::default()
    };
    wake_for_message(
        &audience,
        &wakes,
        &channel_message(Uuid::now_v7()),
        &CancellationToken::new(),
    )
    .await;
    wakes.settled().await;
    assert_eq!(*waker.woken.lock().unwrap(), vec![ADA.to_owned()]);
}

#[tokio::test(start_paused = true)]
async fn a_lookup_that_keeps_failing_is_tried_until_it_succeeds() {
    let waker = Arc::new(FakeWaker::default());
    let wakes = MessageWakes::new(Arc::new(CoalescedWaker::new(Arc::clone(&waker))));
    let audience = FakeAudience {
        teammates: vec![(user(ADA), WakeCause::Mention)],
        failures: Mutex::new(5),
        ..FakeAudience::default()
    };
    let woke = wake_for_message(
        &audience,
        &wakes,
        &channel_message(Uuid::now_v7()),
        &CancellationToken::new(),
    )
    .await;
    wakes.settled().await;
    assert_eq!(woke, MessageWake::Started);
    assert_eq!(*audience.lookups.lock().unwrap(), 6);
    assert_eq!(*waker.woken.lock().unwrap(), vec![ADA.to_owned()]);
}

#[tokio::test(start_paused = true)]
async fn a_shutdown_while_the_lookup_fails_leaves_the_message_unhandled() {
    let waker = Arc::new(FakeWaker::default());
    let wakes = MessageWakes::new(Arc::new(CoalescedWaker::new(Arc::clone(&waker))));
    let audience = FakeAudience {
        teammates: vec![(user(ADA), WakeCause::Mention)],
        failures: Mutex::new(u32::MAX),
        ..FakeAudience::default()
    };
    let shutdown = CancellationToken::new();
    shutdown.cancel();
    let woke = wake_for_message(
        &audience,
        &wakes,
        &channel_message(Uuid::now_v7()),
        &shutdown,
    )
    .await;
    wakes.settled().await;
    assert_eq!(woke, MessageWake::ShutDown);
    assert!(waker.woken.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_message_outside_channels_without_mentions_looks_nobody_up() {
    let waker = Arc::new(FakeWaker::default());
    let wakes = MessageWakes::new(Arc::new(CoalescedWaker::new(Arc::clone(&waker))));
    let audience = FakeAudience {
        teammates: vec![(user(ADA), WakeCause::ChannelMessage)],
        ..FakeAudience::default()
    };
    let comment = PostedMessage {
        channel: None,
        ..channel_message(Uuid::now_v7())
    };
    wake_for_message(&audience, &wakes, &comment, &CancellationToken::new()).await;
    wakes.settled().await;
    assert_eq!(*audience.lookups.lock().unwrap(), 0);
    assert!(waker.woken.lock().unwrap().is_empty());
}

async fn person(pool: &PgPool, id: &str) {
    let email = id.trim_start_matches("macro|");
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
        macro_user_id,
        email,
        format!("cus_{email}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, name, macro_user_id) VALUES ($1, $2, $2, $3)"#,
        id,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn teammate(pool: &PgPool, id: &str, team: Uuid) {
    person(pool, id).await;
    sqlx::query!(
        "INSERT INTO team_agents (user_id, team_id, persona_seed) VALUES ($1, $2, '{}')",
        id,
        team,
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn channel(pool: &PgPool, kind: &str, members: &[&str]) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO comms_channels (id, channel_type, owner_id) VALUES ($1, $2::text::comms_channel_type, $3)",
        id,
        kind,
        members[0],
    )
    .execute(pool)
    .await
    .unwrap();
    for member in members {
        sqlx::query!(
            "INSERT INTO comms_channel_participants (channel_id, user_id, role, joined_at) VALUES ($1, $2, 'member', now())",
            id,
            member,
        )
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

async fn post(pool: &PgPool, channel: Uuid, sender: &str, thread: Option<Uuid>) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO comms_messages (id, sender_id, content, parent_entity_type, parent_entity_id, thread_id)
         VALUES ($1, $2, 'hi', 'channel', $3, $4)",
        id,
        sender,
        channel.to_string(),
        thread,
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

async fn woken_for(pool: &PgPool, message: PostedMessage) -> Vec<(String, WakeCause)> {
    let mut woken: Vec<_> = PgTeammateAudience::new(pool.clone())
        .teammates_to_wake(&message)
        .await
        .unwrap()
        .into_iter()
        .map(|(agent, cause)| (agent.as_ref().to_owned(), cause))
        .collect();
    woken.sort_by(|a, b| a.0.cmp(&b.0));
    woken
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn teammates_are_woken_for_their_dms_threads_and_mentions(pool: PgPool) {
    person(&pool, PERSON).await;
    let team = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Team', $2)",
        team,
        PERSON,
    )
    .execute(&pool)
    .await
    .unwrap();
    for agent in [ADA, BEA, CAL] {
        teammate(&pool, agent, team).await;
    }
    let dm = channel(&pool, "direct_message", &[PERSON, ADA]).await;
    let room = channel(&pool, "private", &[PERSON, ADA, BEA]).await;

    // A direct message wakes the teammate in it, but not for its own.
    assert_eq!(
        woken_for(&pool, channel_message(dm)).await,
        vec![(ADA.to_owned(), WakeCause::ChannelMessage)]
    );
    assert!(
        woken_for(
            &pool,
            PostedMessage {
                sender: ADA.to_owned(),
                ..channel_message(dm)
            }
        )
        .await
        .is_empty()
    );

    // Mentioned in its own DM, it is woken once, for the mention.
    assert_eq!(
        woken_for(
            &pool,
            PostedMessage {
                mentioned: vec![ADA.to_owned()],
                ..channel_message(dm)
            }
        )
        .await,
        vec![(ADA.to_owned(), WakeCause::Mention)]
    );

    // In a group channel, a plain message wakes nobody; a reply wakes the
    // teammates who posted in its thread.
    assert!(woken_for(&pool, channel_message(room)).await.is_empty());
    let root = post(&pool, room, PERSON, None).await;
    post(&pool, room, BEA, Some(root)).await;
    assert_eq!(
        woken_for(
            &pool,
            PostedMessage {
                thread: Some(root),
                ..channel_message(room)
            }
        )
        .await,
        vec![(BEA.to_owned(), WakeCause::ChannelMessage)]
    );

    // A mention wakes a teammate wherever it is, and a person is never woken.
    assert_eq!(
        woken_for(
            &pool,
            PostedMessage {
                mentioned: vec![CAL.to_owned(), PERSON.to_owned()],
                ..channel_message(room)
            }
        )
        .await,
        vec![(CAL.to_owned(), WakeCause::Mention)]
    );
    assert_eq!(
        woken_for(
            &pool,
            PostedMessage {
                channel: None,
                thread: None,
                sender: PERSON.to_owned(),
                mentioned: vec![ADA.to_owned()],
            }
        )
        .await,
        vec![(ADA.to_owned(), WakeCause::Mention)]
    );
}
