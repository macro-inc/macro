use std::sync::Mutex;

use chrono::TimeZone;
use entity_access::domain::models::EntityType;
use feature_flags::{FlagSnapshot, FlagValue};
use macro_user_id::cowlike::CowLike;
use rootcause::Report;
use uuid::Uuid;

use super::*;
use crate::domain::browser_network::ProxyCountry;
use crate::domain::models::{CreatedAccount, NewAgentAccount, PersonaSeed};
use crate::domain::service::AGENT_TEAMMATES_FLAG;

const ADMIN: &str = "macro|admin@example.com";
const AGENT: &str = "macro|ada-1@agents.macro.invalid";
const TEAM: &str = "0193a1b2-0000-7000-8000-0000000000aa";
const OTHER_TEAM: &str = "0193a1b2-0000-7000-8000-0000000000bb";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn receipt(team: &str) -> EntityAccessReceipt<AdminTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(user(ADMIN), team, EntityType::Team)
}

/// One agent, on `TEAM`.
struct OneAgent;

impl TeamAgentRepository for OneAgent {
    type Err = std::convert::Infallible;

    async fn create_account(&self, _: &NewAgentAccount) -> Result<CreatedAccount, Self::Err> {
        unreachable!("oversight never creates")
    }
    async fn delete_account(&self, _: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        unreachable!("oversight never deletes")
    }
    async fn remove_seat(&self, _: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        unreachable!("oversight never removes")
    }
    async fn get(
        &self,
        user_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<TeamAgentRecord>, Self::Err> {
        if user_id.as_ref() != AGENT {
            return Ok(None);
        }
        Ok(Some(TeamAgentRecord {
            user_id: user(AGENT),
            team_id: Uuid::parse_str(TEAM).unwrap(),
            created_by: Some(user(ADMIN)),
            persona_seed: PersonaSeed {
                creator_id: Some(user(ADMIN)),
                name: "Ada".to_owned(),
                job_description: String::new(),
                personality: String::new(),
                voice: None,
                portrait: None,
            },
            created_at: Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
            first_online_at: None,
            activity: None,
            browser_country: ProxyCountry::default(),
        }))
    }
    async fn list_for_team(&self, _: Uuid) -> Result<Vec<TeamAgentRecord>, Self::Err> {
        unreachable!("oversight reads one agent")
    }
    async fn update_profile(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Uuid,
        _: &crate::domain::models::TeamAgentProfileChange,
    ) -> Result<bool, Self::Err> {
        unreachable!("oversight never edits")
    }
    async fn mark_online(&self, _: &MacroUserIdStr<'_>) -> Result<(), Self::Err> {
        unreachable!("oversight never writes")
    }
    async fn set_browser_country(
        &self,
        _: &MacroUserIdStr<'_>,
        _: ProxyCountry,
    ) -> Result<(), Self::Err> {
        unreachable!("oversight never writes")
    }
    async fn set_browser_network_key(
        &self,
        _: &MacroUserIdStr<'_>,
        _: Option<crate::domain::browser_network::key::BrowserNetworkKeyHash>,
    ) -> Result<(), Self::Err> {
        unreachable!("oversight never writes")
    }
}

struct Flags(bool);

impl FeatureFlags for Flags {
    async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
        Ok(FlagSnapshot::new([(
            AGENT_TEAMMATES_FLAG.to_owned(),
            FlagValue::Boolean(self.0),
        )]))
    }
}

/// One message in Ada's mailbox, and every read it answered.
#[derive(Default)]
struct Mailbox {
    reads: Mutex<Vec<String>>,
}

fn ada_mail() -> TeamAgentMail {
    TeamAgentMail {
        id: "msg-1".to_owned(),
        thread_id: Some("thread-1".to_owned()),
        direction: TeamAgentMailDirection::Inbound,
        from: "vendor@example.com".to_owned(),
        to: vec!["ada@example.net".to_owned()],
        cc: vec![],
        subject: "Invoice".to_owned(),
        text_body: Some("Hello Ada,\n\n  the invoice\tis attached.\n".to_owned()),
        html_body: Some("<p>Hello Ada,</p><p>the invoice is attached.</p>".to_owned()),
        replyless_html_body: Some("<p>Hello Ada,</p>".to_owned()),
        created_at: Some(Utc.with_ymd_and_hms(2026, 11, 30, 9, 0, 0).unwrap()),
    }
}

impl AgentMailboxReader for Mailbox {
    async fn mailbox(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentMailbox, TeamAgentError> {
        self.reads.lock().unwrap().push(format!("mailbox {agent}"));
        Ok(TeamAgentMailbox {
            address: Some("ada@example.net".to_owned()),
            notice: None,
            setup: TeamAgentMailboxSetup::Ready,
        })
    }
    async fn messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        _: &MailPageRequest,
    ) -> Result<MailList, TeamAgentError> {
        self.reads.lock().unwrap().push(format!("messages {agent}"));
        Ok(MailList {
            messages: vec![ada_mail()],
            next_cursor: Some("next".to_owned()),
        })
    }
    async fn message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<Option<TeamAgentMail>, TeamAgentError> {
        self.reads
            .lock()
            .unwrap()
            .push(format!("message {agent} {message_id}"));
        Ok((message_id == "msg-1").then(ada_mail))
    }
    async fn index(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&TeamAgentMailCursor>,
    ) -> Result<TeamAgentMailIndexPage, TeamAgentError> {
        self.reads.lock().unwrap().push(match after {
            None => format!("index {agent}"),
            Some(after) => format!("index {agent} after {}", after.message_id),
        });
        Ok(TeamAgentMailIndexPage {
            messages: vec![ada_entry()],
            next: None,
        })
    }
    async fn index_entry(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<Option<TeamAgentMailEntry>, TeamAgentError> {
        self.reads
            .lock()
            .unwrap()
            .push(format!("index entry {agent} {message_id}"));
        Ok((message_id == "msg-1").then(ada_entry))
    }
}

fn ada_entry() -> TeamAgentMailEntry {
    TeamAgentMailEntry {
        message_id: "msg-1".to_owned(),
        thread_id: Some("thread-1".to_owned()),
        direction: TeamAgentMailDirection::Inbound,
        from: "vendor@example.com".to_owned(),
        to: vec!["ada@example.net".to_owned()],
        cc: vec![],
        subject: "Invoice".to_owned(),
        preview: "Hello Ada,".to_owned(),
        text_body: Some("Hello Ada,\n\nthe invoice is attached.\n".to_owned()),
        at: Utc.with_ymd_and_hms(2026, 11, 30, 9, 0, 0).unwrap(),
        injection_risk: InjectionRisk::Low,
        send_state: None,
        send_at: None,
    }
}

/// Two days of usage in November 2026, and every range asked for.
#[derive(Default)]
struct Costs {
    ranges: Mutex<Vec<(DateTime<Utc>, DateTime<Utc>)>>,
}

impl AgentModelCosts for Costs {
    async fn daily_model_cost(
        &self,
        _: &MacroUserIdStr<'_>,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
    ) -> Result<Vec<DailyModelCost>, TeamAgentError> {
        self.ranges.lock().unwrap().push((start, end));
        Ok(vec![
            // Agent session usage, recorded with `count_usage` false, is
            // spent but not counted against the allowance.
            DailyModelCost {
                day: NaiveDate::from_ymd_opt(2026, 11, 2).unwrap(),
                cost_cents: 125,
                counted_cost_cents: 0,
            },
            // A counted row counts in both.
            DailyModelCost {
                day: NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
                cost_cents: 7,
                counted_cost_cents: 7,
            },
        ])
    }
}

type Oversight = AgentOversight<OneAgent, Flags, Mailbox, Costs>;

fn oversight(enabled: bool) -> Oversight {
    AgentOversight::new(
        OneAgent,
        Some(Flags(enabled)),
        Mailbox::default(),
        Costs::default(),
    )
}

#[tokio::test]
async fn an_admin_reads_their_agents_mail_with_one_line_previews() {
    let oversight = oversight(true);
    let agent = user(AGENT);

    let mailbox = oversight.mailbox(receipt(TEAM), &agent).await.unwrap();
    let page = oversight
        .mail(receipt(TEAM), &agent, MailPageRequest::default())
        .await
        .unwrap();
    let message = oversight
        .mail_message(receipt(TEAM), &agent, "msg-1")
        .await
        .unwrap();
    let missing = oversight.mail_message(receipt(TEAM), &agent, "msg-2").await;

    assert_eq!(mailbox.address.as_deref(), Some("ada@example.net"));
    assert_eq!(page.next_cursor.as_deref(), Some("next"));
    assert_eq!(
        page.messages[0].preview.as_deref(),
        Some("Hello Ada, the invoice is attached.")
    );
    assert_eq!(message, ada_mail());
    assert!(matches!(missing, Err(TeamAgentError::MessageNotFound)));
}

/// An admin of another team, or a request naming an account that isn't an
/// agent, reads nothing: the mailbox and costs are never asked.
#[tokio::test]
async fn another_teams_admin_reads_nothing() {
    let oversight = oversight(true);

    let other_team = oversight.mailbox(receipt(OTHER_TEAM), &user(AGENT)).await;
    let other_team_mail = oversight
        .mail(
            receipt(OTHER_TEAM),
            &user(AGENT),
            MailPageRequest::default(),
        )
        .await;
    let other_team_message = oversight
        .mail_message(receipt(OTHER_TEAM), &user(AGENT), "msg-1")
        .await;
    let other_team_costs = oversight
        .costs(receipt(OTHER_TEAM), &user(AGENT), None)
        .await;
    let other_team_index = oversight
        .mail_index(receipt(OTHER_TEAM), &user(AGENT), None)
        .await;
    let other_team_entry = oversight
        .mail_entry(receipt(OTHER_TEAM), &user(AGENT), "msg-1")
        .await;
    let a_person = oversight
        .mailbox(receipt(TEAM), &user("macro|person@example.com"))
        .await;

    assert!(matches!(other_team, Err(TeamAgentError::NotFound)));
    assert!(matches!(other_team_mail, Err(TeamAgentError::NotFound)));
    assert!(matches!(other_team_message, Err(TeamAgentError::NotFound)));
    assert!(matches!(other_team_costs, Err(TeamAgentError::NotFound)));
    assert!(matches!(other_team_index, Err(TeamAgentError::NotFound)));
    assert!(matches!(other_team_entry, Err(TeamAgentError::NotFound)));
    assert!(matches!(a_person, Err(TeamAgentError::NotFound)));
    assert!(oversight.mailboxes.reads.lock().unwrap().is_empty());
    assert!(oversight.costs.ranges.lock().unwrap().is_empty());
}

#[tokio::test]
async fn nothing_is_read_outside_the_rollout() {
    let oversight = oversight(false);

    let mailbox = oversight.mailbox(receipt(TEAM), &user(AGENT)).await;
    let costs = oversight.costs(receipt(TEAM), &user(AGENT), None).await;

    assert!(matches!(mailbox, Err(TeamAgentError::NotEnabled)));
    assert!(matches!(costs, Err(TeamAgentError::NotEnabled)));
    assert!(oversight.mailboxes.reads.lock().unwrap().is_empty());
}

#[tokio::test]
async fn costs_cover_every_day_of_the_utc_month_asked_for() {
    let oversight = oversight(true);

    let costs = oversight
        .costs(
            receipt(TEAM),
            &user(AGENT),
            Some(CostMonth::parse("2026-11").unwrap()),
        )
        .await
        .unwrap();

    assert_eq!(
        *oversight.costs.ranges.lock().unwrap(),
        [(
            Utc.with_ymd_and_hms(2026, 11, 1, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap(),
        )]
    );
    assert_eq!(costs.month, "2026-11");
    assert_eq!(costs.currency, CostCurrency::Usd);
    assert_eq!(costs.days.len(), 30);
    assert_eq!(
        costs.days[0].date,
        NaiveDate::from_ymd_opt(2026, 11, 1).unwrap()
    );
    assert_eq!(costs.days[0].model_cost_cents, 0);
    assert_eq!(costs.days[1].model_cost_cents, 125);
    assert_eq!(costs.days[29].model_cost_cents, 7);
    assert_eq!(costs.model_cost_cents, 132);
    assert_eq!(costs.total_cost_cents, 132);
    assert_eq!(costs.counted_cost_cents, 7);
}

#[test]
fn a_month_is_four_digit_year_and_two_digit_month() {
    assert_eq!(
        CostMonth::parse("2028-02").unwrap().days().count(),
        29,
        "a leap February"
    );
    assert_eq!(
        CostMonth::parse("2026-12").unwrap().bounds().1,
        Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap()
    );
    for invalid in [
        "2026-13",
        "2026-1",
        "2026-00",
        "26-11",
        "2026-11-01",
        "november",
    ] {
        assert!(
            matches!(CostMonth::parse(invalid), Err(TeamAgentError::InvalidMonth)),
            "{invalid}"
        );
    }
    assert_eq!(
        CostMonth::containing(Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 59).unwrap())
            .unwrap()
            .label(),
        "2026-12"
    );
    // The last month chrono represents has no next month to end at.
    assert!(matches!(
        CostMonth::containing(DateTime::<Utc>::MAX_UTC),
        Err(TeamAgentError::InvalidMonth)
    ));
}

#[test]
fn a_long_body_previews_as_its_first_characters() {
    let long = "word ".repeat(100);

    let preview = preview(Some(&long)).unwrap();

    assert_eq!(preview.chars().count(), PREVIEW_CHARS);
    assert!(preview.ends_with('…'));
    assert_eq!(super::preview(Some(" \n\t ")), None);
    assert_eq!(super::preview(None), None);
}

#[tokio::test]
async fn an_admin_reads_their_agents_mailbox_index_and_one_entry() {
    let oversight = oversight(true);
    let agent = user(AGENT);
    let after = TeamAgentMailCursor {
        at: Utc.with_ymd_and_hms(2026, 11, 30, 10, 0, 0).unwrap(),
        message_id: "msg-9".to_owned(),
    };

    let page = oversight
        .mail_index(receipt(TEAM), &agent, Some(after))
        .await
        .unwrap();
    let entry = oversight
        .mail_entry(receipt(TEAM), &agent, "msg-1")
        .await
        .unwrap();
    let missing = oversight.mail_entry(receipt(TEAM), &agent, "msg-2").await;

    assert_eq!(page.messages, vec![ada_entry()]);
    assert_eq!(entry, ada_entry());
    assert!(matches!(missing, Err(TeamAgentError::MessageNotFound)));
    assert_eq!(
        *oversight.mailboxes.reads.lock().unwrap(),
        vec![
            format!("index {AGENT} after msg-9"),
            format!("index entry {AGENT} msg-1"),
            format!("index entry {AGENT} msg-2"),
        ]
    );
}
