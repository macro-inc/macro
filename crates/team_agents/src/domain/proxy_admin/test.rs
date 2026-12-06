//! The proxies commands over a recording pool: counts out, never a host or
//! sign-in.

use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;
use crate::domain::browser_network::{AgentBrowserNetwork, ProxyFailed};
use crate::domain::browser_proxies::{
    BrowserNetworkEvents, ComputerCaller, EventCursor, ImportedProxy, RoundReport,
};

const PASSWORD: &str = "hunter2-secret";

/// One imported proxy as the recording keeps it: where, how, and until when.
type ImportedTerms = (ProxyCountry, ProxyScheme, Option<DateTime<Utc>>);

/// The pool's operator calls, recorded: what each import was given.
#[derive(Default)]
struct Recording {
    imports: Mutex<Vec<Vec<ImportedTerms>>>,
    drains: Mutex<u32>,
}

impl BrowserProxyService for Recording {
    async fn caller_of(
        &self,
        _: crate::domain::models::ComputerId,
    ) -> Result<ComputerCaller, TeamAgentError> {
        Err(TeamAgentError::Forbidden("no computers here"))
    }
    async fn own_network(&self, _: ComputerCaller) -> Result<AgentBrowserNetwork, TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
    async fn observed(
        &self,
        _: ComputerCaller,
        _: (uuid::Uuid, i64),
        _: crate::domain::browser_proxies::lease::Observation,
    ) -> Result<(), TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
    async fn report_failed(&self, _: ComputerCaller, _: ProxyFailed) -> Result<(), TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
    async fn import(&self, proxies: Vec<ImportedProxy>) -> Result<ImportReport, TeamAgentError> {
        let added = u32::try_from(proxies.len()).unwrap();
        self.imports.lock().unwrap().push(
            proxies
                .into_iter()
                .map(|proxy| (proxy.country, proxy.scheme, proxy.expires_at))
                .collect(),
        );
        Ok(ImportReport {
            added,
            assigned: 1,
            ..ImportReport::default()
        })
    }
    async fn drain(&self) -> Result<u32, TeamAgentError> {
        *self.drains.lock().unwrap() += 1;
        Ok(2)
    }
    async fn round(&self) -> RoundReport {
        unreachable!("only the operator routes are tested")
    }
    async fn counts(&self) -> Result<PoolCounts, TeamAgentError> {
        Ok(PoolCounts {
            usable: 10,
            leased: 3,
            bad: 1,
            lapsed: 0,
            waiting: 2,
            waiting_asking: 1,
        })
    }
    async fn exit_of(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<crate::domain::browser_network::ProxyUpstream>, TeamAgentError> {
        unreachable!("not a route")
    }

    async fn events(
        &self,
        _: EntityAccessReceipt<AdminTeamRole>,
        _: &MacroUserIdStr<'_>,
        _: Option<EventCursor>,
        _: u16,
    ) -> Result<BrowserNetworkEvents, TeamAgentError> {
        unreachable!("only the operator routes are tested")
    }
}

fn admin() -> (Arc<Recording>, ProxyAdmin<Recording>) {
    let pool = Arc::new(Recording::default());
    (Arc::clone(&pool), ProxyAdmin::new(pool))
}

fn import(lines: Vec<String>, expires: Option<NaiveDate>) -> ProxyCommand {
    ProxyCommand::Import {
        country: ProxyCountry::US,
        scheme: ProxyScheme::Http,
        expires,
        lines: ProxyLines::new(lines),
        dry_run: false,
    }
}

#[tokio::test]
async fn an_import_lands_every_line_and_answers_counts_only() {
    let (pool, admin) = admin();

    let outcome = admin
        .run(import(
            vec![
                "# a provider's comment".to_owned(),
                format!("10.0.0.1:12323:user:{PASSWORD}"),
                String::new(),
                format!("10.0.0.2:12323:user:{PASSWORD}"),
                format!("10.0.0.1:12323:user:{PASSWORD}"),
            ],
            NaiveDate::from_ymd_opt(2027, 1, 31),
        ))
        .await
        .unwrap();

    let text = serde_json::to_string(&outcome).unwrap();
    assert!(
        !text.contains(PASSWORD) && !text.contains("10.0.0."),
        "{text}"
    );
    assert_eq!(
        outcome,
        ProxyOutcome::Imported {
            read: 2,
            added: 2,
            rotated: 0,
            revived: 0,
            unchanged: 0,
            assigned: 1,
        }
    );
    let lapses = "2027-02-01T00:00:00Z".parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        *pool.imports.lock().unwrap(),
        vec![vec![
            (ProxyCountry::US, ProxyScheme::Http, Some(lapses)),
            (ProxyCountry::US, ProxyScheme::Http, Some(lapses)),
        ]]
    );
}

#[tokio::test]
async fn a_malformed_list_is_refused_by_line_number_without_its_text() {
    let (pool, admin) = admin();

    let error = admin
        .run(import(
            vec![
                format!("10.0.0.1:12323:user:{PASSWORD}"),
                format!("10.0.0.2-no-port-{PASSWORD}"),
            ],
            None,
        ))
        .await
        .unwrap_err();

    let text = error.to_string();
    assert!(matches!(error, ProxyAdminError::List(_)));
    assert!(text.contains("line 2"), "{text}");
    assert!(!text.contains(PASSWORD), "{text}");
    assert!(pool.imports.lock().unwrap().is_empty());
}

#[test]
fn a_command_never_shows_its_list() {
    let command = import(vec![format!("10.0.0.1:12323:user:{PASSWORD}")], None);

    let shown = format!("{command:?}");

    assert!(
        !shown.contains(PASSWORD) && !shown.contains("10.0.0."),
        "{shown}"
    );
    assert!(shown.contains("1 lines"), "{shown}");
}

#[tokio::test]
async fn status_and_drain_answer_the_pools_counts() {
    let (pool, admin) = admin();
    let counts = ProxyCounts {
        usable: 10,
        leased: 3,
        free: 7,
        bad: 1,
        lapsed: 0,
        waiting: 2,
        waiting_asking: 1,
    };

    let status = admin.run(ProxyCommand::Status {}).await.unwrap();
    let drained = admin.run(ProxyCommand::Drain {}).await.unwrap();

    assert_eq!(status, ProxyOutcome::Counts { counts });
    assert_eq!(
        drained,
        ProxyOutcome::Drained {
            assigned: 2,
            counts,
        }
    );
    assert_eq!(*pool.drains.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_dry_run_counts_a_valid_list_and_imports_nothing() {
    let (pool, admin) = admin();

    let outcome = admin
        .run(ProxyCommand::Import {
            country: ProxyCountry::US,
            scheme: ProxyScheme::Http,
            expires: None,
            lines: ProxyLines::new(vec![format!("10.0.0.1:12323:user:{PASSWORD}")]),
            dry_run: true,
        })
        .await
        .unwrap();

    assert_eq!(outcome, ProxyOutcome::WouldImport { read: 1 });
    assert!(pool.imports.lock().unwrap().is_empty());
}
