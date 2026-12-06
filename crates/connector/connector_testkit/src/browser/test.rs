//! The browser against a scripted `HostedFlow` double (the real service is
//! still a stub) and a real `FakeVendor`.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use connector_core::model::{ConnectSession, Field, SessionId};

use super::*;
use crate::vendor::Profile;
use crate::{Canaries, ManualClock, modes};

const ORIGIN: &str = "https://connect.macro.com";
const CALLBACK: &str = "https://connect.macro.com/v1/oauth/callback";
const DONE: &str = "https://macro.com/app/connected?session=sess_1";

type PageFn = dyn Fn(Input) -> connector_core::model::Result<Screen> + Send + Sync;
type CallbackFn =
    dyn Fn(BTreeMap<String, String>) -> connector_core::model::Result<Screen> + Send + Sync;

/// A hosted flow that answers from two closures and records what reached it.
struct Scripted {
    page: Box<PageFn>,
    callback: Box<CallbackFn>,
    seen: Mutex<Vec<String>>,
}

impl Scripted {
    fn new(
        page: impl Fn(Input) -> connector_core::model::Result<Screen> + Send + Sync + 'static,
        callback: impl Fn(BTreeMap<String, String>) -> connector_core::model::Result<Screen>
        + Send
        + Sync
        + 'static,
    ) -> Arc<Scripted> {
        Arc::new(Scripted {
            page: Box::new(page),
            callback: Box::new(callback),
            seen: Mutex::new(Vec::new()),
        })
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait]
impl HostedFlow for Scripted {
    async fn page(
        &self,
        session: &SessionId,
        input: Input,
    ) -> connector_core::model::Result<Screen> {
        assert_eq!(session.0, "sess_1");
        let what = match &input {
            Input::Start => "start".to_owned(),
            Input::Form(values) => format!(
                "form {}",
                values
                    .iter()
                    .map(|(k, v)| format!("{k}={}", v.0))
                    .collect::<Vec<_>>()
                    .join("&")
            ),
            Input::Callback(_) => "callback via page".to_owned(),
        };
        self.seen.lock().unwrap().push(what);
        (self.page)(input)
    }

    async fn callback(
        &self,
        query: BTreeMap<String, String>,
    ) -> connector_core::model::Result<Screen> {
        self.seen
            .lock()
            .unwrap()
            .push(format!("callback {query:?}"));
        (self.callback)(query)
    }
}

fn session() -> ConnectSession {
    ConnectSession {
        id: SessionId("sess_1".into()),
        url: Url::parse(&format!("{ORIGIN}/connect/sess_1")).unwrap(),
        expires_at: crate::T0 + 600,
    }
}

fn vendor_with(profile: Profile, redirect: &str) -> (FakeVendor, Canaries, String) {
    let canaries = Canaries::new(3);
    let vendor = FakeVendor::new(Arc::new(ManualClock::default()), canaries.clone());
    let secrets = vendor.install(profile, &Url::parse(redirect).unwrap());
    let client = secrets.clients.map(|c| c.current.id.0).unwrap_or_default();
    (vendor, canaries, client)
}

fn notion_authorize(client: &str, redirect: &str) -> Url {
    let mut u = Url::parse("https://api.notion.com/v1/oauth/authorize").unwrap();
    u.query_pairs_mut()
        .append_pair("owner", "user")
        .append_pair("response_type", "code")
        .append_pair("client_id", client)
        .append_pair("redirect_uri", redirect)
        .append_pair("state", "sess_1.xyz");
    u
}

fn done() -> connector_core::model::Result<Screen> {
    Ok(Screen::Done {
        redirect: Url::parse(DONE).unwrap(),
    })
}

fn browser(flow: Arc<Scripted>, vendor: FakeVendor) -> Browser {
    Browser::new(flow, vendor, Url::parse(ORIGIN).unwrap())
}

#[tokio::test]
async fn an_oauth_flow_goes_to_the_vendor_and_back_to_done() {
    let (vendor, canaries, client) = vendor_with(modes::oauth_code().profile, CALLBACK);
    let authorize = notion_authorize(&client, CALLBACK);
    let flow = Scripted::new(
        move |_| Ok(Screen::Step(Step::Redirect(authorize.clone()))),
        |q| {
            assert_eq!(q["state"], "sess_1.xyz");
            assert!(q["code"].starts_with("cnry_code_"));
            done()
        },
    );
    let mut b = browser(flow.clone(), vendor.clone());
    let end = b
        .connect(&session(), "oauth_code", &Consent::approve("alice"))
        .await
        .unwrap();
    assert_eq!(end.as_str(), DONE);
    assert_eq!(flow.seen().len(), 2);
    assert_eq!(vendor.stats("oauth_code").authorizations, 1);
    let transcript = b.transcript().join("\n");
    assert!(transcript.contains("open https://connect.macro.com/connect/sess_1"));
    assert!(transcript.contains("code=%3Ccode%3E"), "{transcript}");
    canaries.assert_absent("the transcript", &transcript);
}

#[tokio::test]
async fn decline_reaches_the_callback_with_access_denied() {
    let (vendor, _, client) = vendor_with(modes::oauth_code().profile, CALLBACK);
    let authorize = notion_authorize(&client, CALLBACK);
    let flow = Scripted::new(
        move |_| Ok(Screen::Step(Step::Redirect(authorize.clone()))),
        |q| {
            assert_eq!(q["error"], "access_denied");
            done()
        },
    );
    let mut b = browser(flow, vendor);
    assert!(
        b.connect(&session(), "oauth_code", &Consent::Decline)
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_form_is_filled_with_typed_values_first_then_the_vendors() {
    let (vendor, _, _) = vendor_with(modes::basic().profile, CALLBACK);
    let password = vendor.typed("basic", "alice", "password").unwrap();
    let field = |name: &str, secret: bool| Field {
        name: name.into(),
        label: name.into(),
        secret,
        config: false,
        note: None,
    };
    let fields = vec![
        field("username", false),
        field("password", true),
        field("extra", false),
    ];
    let make = || {
        let fields = fields.clone();
        Scripted::new(
            move |input| match input {
                Input::Start => Ok(Screen::Step(Step::Form(fields.clone()))),
                _ => done(),
            },
            |_| panic!("no callback in a form flow"),
        )
    };
    let flow = make();
    let mut b = browser(flow.clone(), vendor.clone());
    b.connect(&session(), "basic", &Consent::approve("alice"))
        .await
        .unwrap();
    assert_eq!(
        flow.seen()[1],
        format!("form extra=&password={password}&username=alice")
    );
    assert!(
        b.transcript().iter().all(|l| !l.contains(&password)),
        "typed secrets stay out of the transcript"
    );

    let flow = make();
    let mut b = browser(flow.clone(), vendor);
    let typed = Consent::Typed {
        account: "alice".into(),
        values: BTreeMap::from([("password".to_owned(), "wrong".to_owned())]),
    };
    b.connect(&session(), "basic", &typed).await.unwrap();
    assert_eq!(flow.seen()[1], "form extra=&password=wrong&username=alice");
}

#[tokio::test]
async fn a_vendor_refusal_stops_the_flow() {
    let (vendor, _, client) = vendor_with(modes::oauth_code().profile, CALLBACK);
    let authorize = notion_authorize(&client, "https://connect.macro.com/elsewhere");
    let flow = Scripted::new(
        move |_| Ok(Screen::Step(Step::Redirect(authorize.clone()))),
        |_| panic!("the vendor never sends the browser back"),
    );
    let mut b = browser(flow, vendor);
    assert_eq!(
        b.connect(&session(), "oauth_code", &Consent::approve("alice"))
            .await,
        Err(BrowserError::Vendor(Refusal::RedirectUriMismatch))
    );
    assert!(
        b.transcript()
            .last()
            .unwrap()
            .contains("RedirectUriMismatch")
    );
}

#[tokio::test]
async fn a_redirect_to_the_service_goes_straight_to_its_callback() {
    let (vendor, _, _) = vendor_with(Profile::site("nobody"), CALLBACK);
    let flow = Scripted::new(
        |_| {
            Ok(Screen::Step(Step::Redirect(
                Url::parse(&format!("{CALLBACK}?state=s&code=c")).unwrap(),
            )))
        },
        |q| {
            assert_eq!(q["code"], "c");
            done()
        },
    );
    let mut b = browser(flow.clone(), vendor.clone());
    b.connect(&session(), "nobody", &Consent::approve("alice"))
        .await
        .unwrap();
    assert!(vendor.requests().is_empty());
}

#[tokio::test]
async fn redirects_off_the_callback_are_unexpected() {
    // The service sends the browser to one of its own pages that isn't the callback.
    let (vendor, _, _) = vendor_with(Profile::site("nobody"), CALLBACK);
    let other = Url::parse(&format!("{ORIGIN}/somewhere")).unwrap();
    let to = other.clone();
    let flow = Scripted::new(
        move |_| Ok(Screen::Step(Step::Redirect(to.clone()))),
        |_| done(),
    );
    let mut b = browser(flow, vendor);
    assert_eq!(
        b.connect(&session(), "nobody", &Consent::approve("alice"))
            .await,
        Err(BrowserError::Unexpected(other))
    );

    // The vendor sends the browser somewhere that isn't the service.
    let elsewhere = "https://elsewhere.example.com/cb";
    let (vendor, _, client) = vendor_with(modes::oauth_code().profile, elsewhere);
    let authorize = notion_authorize(&client, elsewhere);
    let flow = Scripted::new(
        move |_| Ok(Screen::Step(Step::Redirect(authorize.clone()))),
        |_| done(),
    );
    let mut b = browser(flow, vendor);
    let res = b
        .connect(&session(), "oauth_code", &Consent::approve("alice"))
        .await;
    assert!(
        matches!(&res, Err(BrowserError::Unexpected(u)) if u.host_str() == Some("elsewhere.example.com")),
        "{res:?}"
    );
}

#[tokio::test]
async fn the_wrong_hosted_page_is_unexpected() {
    let (vendor, _, _) = vendor_with(Profile::site("nobody"), CALLBACK);
    let flow = Scripted::new(|_| done(), |_| done());
    let mut b = browser(flow.clone(), vendor);
    let mut s = session();
    s.url = Url::parse("https://connect.evil.example.com/connect/sess_1").unwrap();
    assert_eq!(
        b.connect(&s, "nobody", &Consent::approve("alice")).await,
        Err(BrowserError::Unexpected(s.url.clone()))
    );
    assert!(flow.seen().is_empty(), "nothing was opened");
}

#[tokio::test]
async fn a_service_error_is_reported() {
    let (vendor, _, _) = vendor_with(Profile::site("nobody"), CALLBACK);
    let flow = Scripted::new(
        |_| Err(Error::Invalid("this link has expired".into())),
        |_| done(),
    );
    let mut b = browser(flow, vendor);
    assert_eq!(
        b.connect(&session(), "nobody", &Consent::approve("alice"))
            .await,
        Err(BrowserError::Service(Error::Invalid(
            "this link has expired".into()
        )))
    );
    assert!(
        b.transcript()
            .last()
            .unwrap()
            .contains("this link has expired")
    );
}

#[tokio::test]
async fn a_looping_flow_stops() {
    let (vendor, _, _) = vendor_with(Profile::site("nobody"), CALLBACK);
    let flow = Scripted::new(|_| Ok(Screen::Step(Step::Form(Vec::new()))), |_| done());
    let mut b = browser(flow.clone(), vendor);
    assert_eq!(
        b.connect(&session(), "nobody", &Consent::approve("alice"))
            .await,
        Err(BrowserError::TooManySteps)
    );
    assert_eq!(flow.seen().len(), 1 + MAX_STEPS);
}
