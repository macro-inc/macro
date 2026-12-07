//! `EdgeClient` against the core it wraps: each port answered over HTTP
//! matches the core's own answer.

use std::collections::BTreeMap;
use std::sync::Arc;

use connector_core::model::{
    ConnectionId, Error, Input, Screen, Secret, SessionId, SessionOutcome, Step,
};
use connector_core::ports::inbound::{Connect, Connections, HostedFlow, Housekeeping, Proxy};
use connector_testkit::world::call::{api_request, read};
use connector_testkit::world::{InProcess, PROD_ORIGIN, WEB_CALLBACK};
use connector_testkit::{Browser, Consent, World, modes};

use super::{EdgeClient, OverHttp};

/// A world whose `service` is the core in process, to compare against.
async fn world() -> World {
    World::new(&InProcess, 7, PROD_ORIGIN, modes::all()).await
}

/// The edge over a second core on the same world's fakes.
fn client(world: &World) -> Arc<EdgeClient> {
    OverHttp::client(&world.env)
}

fn browser(world: &World, client: &Arc<EdgeClient>) -> Browser {
    Browser::new(
        client.clone(),
        world.vendor.clone(),
        world.config.public_origin.clone(),
    )
}

#[tokio::test]
async fn every_mode_connects_calls_and_disconnects_over_http() {
    let world = world().await;
    let client = client(&world);
    let ada = World::user("ada");
    for mode in &world.modes {
        let session = client
            .begin(&ada, mode.target.clone(), world.options())
            .await
            .unwrap_or_else(|e| panic!("{}: begin: {e:?}", mode.name));
        let mut browser = browser(&world, &client);
        let landing = browser
            .connect(&session, &mode.profile.name, &Consent::approve("alice"))
            .await;
        let landing =
            landing.unwrap_or_else(|e| panic!("{}: {e:?}\n{:#?}", mode.name, browser.transcript()));
        assert!(landing.as_str().starts_with(WEB_CALLBACK), "{landing}");
        let connection = match client.session(&ada, &session.id).await {
            Ok(SessionOutcome::Connected(c)) => c,
            other => panic!("{}: {other:?}", mode.name),
        };
        assert_eq!(
            client.get(&ada, &connection.id).await.map(|c| c.id),
            Ok(connection.id.clone())
        );
        assert!(
            client
                .list(&ada)
                .await
                .is_ok_and(|all| all.iter().any(|c| c.id == connection.id))
        );

        let res = client
            .call(&ada, &connection.id, api_request(mode))
            .await
            .unwrap_or_else(|e| panic!("{}: call: {e:?}", mode.name));
        let direct = world
            .service
            .call(&ada, &connection.id, api_request(mode))
            .await
            .unwrap_or_else(|e| panic!("{}: direct call: {e:?}", mode.name));
        let (over_http, direct) = (read(res).await, read(direct).await);
        assert_eq!(over_http.status, direct.status, "{}", mode.name);
        assert_eq!(over_http.body, direct.body, "{}", mode.name);

        assert_eq!(client.disconnect(&ada, &connection.id).await, Ok(()));
        assert_eq!(
            client.get(&ada, &connection.id).await.map(|c| c.id),
            Err(Error::NotFound)
        );
    }
}

#[tokio::test]
async fn errors_come_back_as_the_cores() {
    let world = world().await;
    let client = client(&world);
    let ada = World::user("ada");
    let unknown = SessionId("no-such-session".into());
    assert_eq!(
        client.session(&ada, &unknown).await.map(|_| ()),
        world.service.session(&ada, &unknown).await.map(|_| ())
    );
    let nobody = ConnectionId("no/such connection".into());
    assert_eq!(
        client.get(&ada, &nobody).await.map(|_| ()),
        Err(Error::NotFound)
    );
    assert_eq!(
        client.disconnect(&ada, &nobody).await,
        world.service.disconnect(&ada, &nobody).await
    );
    let page = client.page(&unknown, Input::Start).await;
    assert_eq!(
        page,
        world.service.page(&unknown, Input::Start).await,
        "a hosted page for no session"
    );
    let mut bad = world.options();
    bad.callback_url = "https://elsewhere.example.com/done".parse().expect("a URL");
    let target = world.modes[0].target.clone();
    assert_eq!(
        client
            .begin(&ada, target.clone(), bad.clone())
            .await
            .map(|_| ()),
        world.service.begin(&ada, target, bad).await.map(|_| ())
    );
}

#[tokio::test]
async fn a_form_reads_back_as_the_fields_the_core_showed() {
    let world = world().await;
    let client = client(&world);
    let ada = World::user("ada");
    let mode = world.mode("api_key").clone();
    let session = client
        .begin(&ada, mode.target.clone(), world.options())
        .await
        .expect("begin");
    // A page opens once: the core's own answer comes from a twin session.
    let twin = client
        .begin(&ada, mode.target.clone(), world.options())
        .await
        .expect("begin");
    let direct = world.service.page(&twin.id, Input::Start).await;
    let over_http = client.page(&session.id, Input::Start).await;
    let Ok(Screen::Step(Step::Form(mut fields))) = direct else {
        panic!("api_key opens on a form: {direct:?}");
    };
    for f in &mut fields {
        f.config = false;
    }
    assert_eq!(over_http, Ok(Screen::Step(Step::Form(fields.clone()))));

    // A wrong key: the form again, with a note on why.
    let values: BTreeMap<String, Secret> = fields
        .iter()
        .map(|f| (f.name.clone(), Secret("wrong <&\" value".into())))
        .collect();
    let again = client.page(&session.id, Input::Form(values)).await;
    match again {
        Ok(Screen::Step(Step::Form(fields))) => {
            assert!(fields.iter().any(|f| f.note.is_some()), "{fields:?}")
        }
        Err(Error::Invalid(_)) => {}
        other => panic!("a refused key: {other:?}"),
    }
}

#[tokio::test]
async fn a_callback_with_no_flow_is_refused_as_the_core_refuses_it() {
    let world = world().await;
    let client = client(&world);
    let query = BTreeMap::from([("state".to_owned(), "forged".to_owned())]);
    assert_eq!(
        client.callback(query.clone()).await,
        world.service.callback(query).await
    );
}

#[tokio::test]
async fn providers_and_housekeeping_match_the_core() {
    let world = world().await;
    let client = client(&world);
    let over_http = client.providers().await.expect("providers");
    let direct = world.service.providers().await.expect("providers");
    assert_eq!(
        serde_json::to_value(over_http).expect("JSON"),
        serde_json::to_value(direct).expect("JSON")
    );
    assert_eq!(client.expire_sessions().await, Ok(0));
    assert_eq!(client.refresh_due(60, 10).await, Ok(0));
}

#[tokio::test]
async fn the_metadata_document_is_the_cores_byte_for_byte() {
    let world = world().await;
    let client = client(&world);
    let host = world.config.public_origin.host_str().expect("a host");
    assert_eq!(
        client.document(host, None).await,
        world.service.client_metadata_document(host, None).await
    );
    assert_eq!(
        client.document("unserved.example.com", None).await,
        world
            .service
            .client_metadata_document("unserved.example.com", None)
            .await
    );
    assert_eq!(
        client.document(host, Some("0123")).await,
        world
            .service
            .client_metadata_document(host, Some("0123"))
            .await
    );
}
