//! A browser on the hosted connect page.
//!
//! The service must match: the hosted page is `<public_origin>/connect/<id>`
//! exactly; the OAuth callback is `<public_origin>/v1/oauth/callback`, whose
//! query reaches `HostedFlow::callback` as it is; a form's values are
//! submitted under the `Field::name`s the form showed.

use std::collections::BTreeMap;
use std::sync::Arc;

use connector_core::model::{ConnectSession, Error, Input, Screen, Secret, Step};
use connector_core::ports::inbound::HostedFlow;
use url::Url;

use crate::vendor::{Consent, FakeVendor, Refusal};

/// The service's OAuth callback path.
pub const CALLBACK_PATH: &str = "/v1/oauth/callback";
/// More screens than this and the flow is looping.
const MAX_STEPS: usize = 16;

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
    ///
    /// `session.url` must be the hosted page on the public origin, else
    /// `Unexpected`. A redirect to the public origin must be the callback,
    /// else `Unexpected`; any other redirect goes to the vendor, whose answer
    /// must be the callback too. Forms are filled from `Consent::Typed`
    /// values first, then what the vendor knows the account types
    /// ([`FakeVendor::typed`]); a field neither knows is left empty.
    pub async fn connect(
        &mut self,
        session: &ConnectSession,
        app: &str,
        consent: &Consent,
    ) -> Result<Url, BrowserError> {
        let mut page = self.public_origin.clone();
        page.set_path(&format!("/connect/{}", session.id.0));
        page.set_query(None);
        page.set_fragment(None);
        if session.url != page {
            self.note(format!("unexpected hosted page {}", session.url));
            return Err(BrowserError::Unexpected(session.url.clone()));
        }
        self.note(format!("open {}", session.url));
        let flow = Arc::clone(&self.flow);
        let res = flow.page(&session.id, Input::Start).await;
        let mut screen = self.service(res)?;
        for _ in 0..MAX_STEPS {
            screen = match screen {
                Screen::Done { redirect } => {
                    self.note(format!("done: {redirect}"));
                    return Ok(redirect);
                }
                Screen::Step(Step::Redirect(url)) => self.follow(url, consent).await?,
                Screen::Step(Step::Form(fields)) => {
                    let values: BTreeMap<String, Secret> = fields
                        .iter()
                        .map(|f| (f.name.clone(), Secret(self.value(app, consent, &f.name))))
                        .collect();
                    let names: Vec<&str> = fields.iter().map(|f| f.name.as_str()).collect();
                    self.note(format!("submit form [{}]", names.join(", ")));
                    let res = flow.page(&session.id, Input::Form(values)).await;
                    self.service(res)?
                }
            };
        }
        self.note("too many screens".into());
        Err(BrowserError::TooManySteps)
    }

    /// Every screen, URL and error the browser was shown, as text, for canary
    /// scans. The service's screens are recorded whole (`Debug`); what the
    /// user typed and the vendor's code on its way back are not, since
    /// neither came from the service.
    pub fn transcript(&self) -> &[String] {
        &self.transcript
    }

    fn note(&mut self, line: String) {
        self.transcript.push(line);
    }

    fn service(
        &mut self,
        res: connector_core::model::Result<Screen>,
    ) -> Result<Screen, BrowserError> {
        match res {
            Ok(screen) => {
                self.note(format!("screen: {screen:?}"));
                Ok(screen)
            }
            Err(e) => {
                self.note(format!("service error: {e:?}"));
                Err(BrowserError::Service(e))
            }
        }
    }

    fn is_service(&self, url: &Url) -> bool {
        url.origin() == self.public_origin.origin()
    }

    /// Follows a redirect the service showed, to the screen that comes next.
    async fn follow(&mut self, url: Url, consent: &Consent) -> Result<Screen, BrowserError> {
        let back = if self.is_service(&url) {
            url
        } else {
            match self.vendor.browse(&url, consent) {
                Ok(back) => {
                    self.note(format!("vendor sent the browser to {}", redacted(&back)));
                    back
                }
                Err(r) => {
                    self.note(format!("vendor refused: {r:?}"));
                    return Err(BrowserError::Vendor(r));
                }
            }
        };
        if !self.is_service(&back) || back.path() != CALLBACK_PATH {
            self.note(format!("unexpected redirect {}", redacted(&back)));
            return Err(BrowserError::Unexpected(back));
        }
        let query: BTreeMap<String, String> = back.query_pairs().into_owned().collect();
        let flow = Arc::clone(&self.flow);
        let res = flow.callback(query).await;
        self.service(res)
    }

    /// What the account types into `field`.
    fn value(&self, app: &str, consent: &Consent, field: &str) -> String {
        if let Consent::Typed { values, .. } = consent
            && let Some(v) = values.get(field)
        {
            return v.clone();
        }
        consent
            .account()
            .and_then(|account| self.vendor.typed(app, account, field))
            .unwrap_or_default()
    }
}

/// `url` with any `code` value hidden: the vendor's, not the service's. A
/// vendor's redirect back to the service carries no other secret.
pub(crate) fn redacted(url: &Url) -> Url {
    let mut out = url.clone();
    if url.query_pairs().any(|(k, _)| k == "code") {
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(k, v)| {
                let v = if k == "code" {
                    "<code>".into()
                } else {
                    v.into_owned()
                };
                (k.into_owned(), v)
            })
            .collect();
        out.query_pairs_mut().clear().extend_pairs(pairs);
    }
    out
}

#[cfg(test)]
mod test;
