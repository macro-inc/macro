//! A browser on the hosted connect page.

use std::sync::Arc;

use connector_core::model::{ConnectSession, Error};
use connector_core::ports::inbound::HostedFlow;
use url::Url;

use crate::vendor::{Consent, FakeVendor, Refusal};

/// Drives a connect flow the way a user's browser does: opens the hosted page
/// (`HostedFlow::page` with `Input::Start`), follows `Step::Redirect` to the
/// vendor's page ([`FakeVendor::browse`]) and back to the service's callback
/// (`HostedFlow::callback`), fills each `Step::Form` (`Input::Form`) as the
/// consent says, until `Screen::Done`.
pub struct Browser {
    flow: Arc<dyn HostedFlow>,
    vendor: FakeVendor,
    public_origin: Url,
    transcript: Vec<String>,
}

/// Why a flow didn't reach `Screen::Done`.
#[derive(Clone, Debug, PartialEq)]
pub enum BrowserError {
    /// The service answered an error.
    Service(Error),
    /// The vendor's page refused to send the browser back.
    Vendor(Refusal),
    /// A redirect went somewhere neither the vendor nor the service serves.
    Unexpected(Url),
    /// More screens than any real flow has.
    TooManySteps,
}

impl Browser {
    /// A browser for the service at `public_origin`, whose vendors `vendor` plays.
    pub fn new(flow: Arc<dyn HostedFlow>, vendor: FakeVendor, public_origin: Url) -> Self {
        Browser {
            flow,
            vendor,
            public_origin,
            transcript: Vec::new(),
        }
    }

    /// Runs the flow at `session.url` to its end, as the user of vendor `app`
    /// choosing `consent`. Returns where the service finally sends the
    /// browser (Macro's callback).
    pub async fn connect(
        &mut self,
        session: &ConnectSession,
        app: &str,
        consent: &Consent,
    ) -> Result<Url, BrowserError> {
        let _ = (
            session,
            app,
            consent,
            &self.flow,
            &self.vendor,
            &self.public_origin,
        );
        todo!("Browser::connect")
    }

    /// Every screen, URL and error the browser was shown, as text, for canary scans.
    pub fn transcript(&self) -> &[String] {
        &self.transcript
    }
}
