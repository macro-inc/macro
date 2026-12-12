//! The Macro SDK hosts a program reaches, computed the same way wherever
//! code runs, so the harness and the code-execution service agree on the
//! allowlist.

use super::SdkEndpoints;

/// A host code mode's SDK reaches, named as the SDK names it. The harness
/// test `every_sdk_host_holds_a_scoped_credential_to_its_scope` says how each
/// host's service holds a scoped session's credential to its scope, and fails
/// for a host the SDK can reach that is missing here.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, strum::EnumIter, strum::EnumString, strum::IntoStaticStr,
)]
#[strum(serialize_all = "kebab-case")]
pub enum SdkHost {
    /// Document content behind the storage service's CDN.
    DocumentContent,
    /// Public static file content.
    StaticContent,
    /// The AI editing worker.
    EditingWorker,
    /// Document storage.
    Storage,
    /// Search, served by document storage.
    Search,
    /// Entity properties, served by document storage.
    Properties,
    /// Authentication.
    Auth,
    /// The agent harness.
    AgentHarness,
    /// Email.
    Email,
    /// Calendar.
    Calendar,
    /// Document cognition.
    Cognition,
    /// Notifications.
    Notification,
    /// Scheduled actions.
    ScheduledAction,
    /// The static file service.
    StaticFiles,
    /// The connection gateway.
    Connection,
    /// Contacts.
    Contacts,
    /// Link unfurling.
    Unfurl,
}

impl SdkHost {
    /// Its base URL in this environment.
    pub fn url(self) -> Result<String, rootcause::Report> {
        use service_urls::{
            AgentHarnessServiceUrl, AiEditingWorkerUrl, AuthServiceUrl, CalendarServiceUrl,
            ConnectionGatewayUrl, ContactsServiceUrl, DocumentCognitionServiceUrl,
            DocumentContentPublicUrl, DocumentStorageServiceUrl, EmailServiceUrl,
            NotificationServiceUrl, ScheduledActionServiceUrl, StaticFilePublicUrl,
            StaticFileServiceUrl, UnfurlServiceUrl,
        };
        Ok(match self {
            Self::DocumentContent => DocumentContentPublicUrl::new()?.to_string(),
            Self::StaticContent => StaticFilePublicUrl::new()?.to_string(),
            Self::EditingWorker => AiEditingWorkerUrl::new()?.to_string(),
            Self::Storage | Self::Search | Self::Properties => {
                DocumentStorageServiceUrl::new()?.to_string()
            }
            Self::Auth => AuthServiceUrl::new()?.to_string(),
            Self::AgentHarness => AgentHarnessServiceUrl::new()?.to_string(),
            Self::Email => EmailServiceUrl::new()?.to_string(),
            Self::Calendar => CalendarServiceUrl::new()?.to_string(),
            Self::Cognition => DocumentCognitionServiceUrl::new()?.to_string(),
            Self::Notification => NotificationServiceUrl::new()?.to_string(),
            Self::ScheduledAction => ScheduledActionServiceUrl::new()?.to_string(),
            Self::StaticFiles => StaticFileServiceUrl::new()?.to_string(),
            Self::Connection => ConnectionGatewayUrl::new()?.to_string(),
            Self::Contacts => ContactsServiceUrl::new()?.to_string(),
            Self::Unfurl => UnfurlServiceUrl::new()?.to_string(),
        })
    }
}

/// Every SDK host's base URL in this environment, and the web app origin
/// its links start with. Read once at startup.
pub fn sdk_endpoints() -> Result<SdkEndpoints, rootcause::Report> {
    use strum::IntoEnumIterator;
    let hosts = SdkHost::iter()
        .map(|host| Ok((<&'static str>::from(host).to_owned(), host.url()?)))
        .collect::<Result<_, rootcause::Report>>()?;
    Ok(SdkEndpoints {
        hosts,
        web_app_url: service_urls::AppServiceUrl::new()?.to_string(),
    })
}
