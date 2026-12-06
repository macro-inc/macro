use std::collections::HashSet;

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Value, json};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, body_string_contains, header, method, path, query_param},
};

use super::{
    Args, RestError, ToolError, call, epoch_ms, has_tool, installed_locations, mint_failure,
    own_location, plan, tools,
};
use crate::outbound::highlevel::HighLevelApi;

/// A token shaped like HighLevel's, with `claims` as its payload.
fn jwt(claims: Value) -> String {
    format!(
        "eyJhbGciOiJSUzI1NiJ9.{}.c2lnbmF0dXJl",
        URL_SAFE_NO_PAD.encode(claims.to_string())
    )
}

fn location_token() -> String {
    jwt(json!({"authClass": "Location", "authClassId": "loc1", "oauthMeta": {"client": "app1"}}))
}

fn company_token() -> String {
    jwt(json!({"authClass": "Company", "authClassId": "co1", "oauthMeta": {"client": "app1"}}))
}

fn api(server: &MockServer) -> HighLevelApi {
    HighLevelApi::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap()
}

async fn run(
    server: &MockServer,
    token: &str,
    name: &str,
    args: Value,
) -> Result<Value, ToolError> {
    call(&api(server), token, name, &args).await
}

fn failed(result: Result<Value, ToolError>) -> String {
    match result {
        Err(ToolError::Failed(message)) => message,
        Err(ToolError::Unauthorized) => panic!("unauthorized"),
        Ok(value) => panic!("succeeded: {value}"),
    }
}

fn args(value: Value) -> Args {
    serde_json::from_value(value).unwrap()
}

fn plan_failure(name: &str, value: Value) -> String {
    match plan(name, &args(value), "loc1") {
        Err(ToolError::Failed(message)) => message,
        _ => panic!("{name} planned a request"),
    }
}

#[test]
fn tool_names_are_unique_and_only_writes_say_so() {
    let definitions = tools();
    let names: HashSet<_> = definitions
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(definitions.len(), 17);
    assert_eq!(names.len(), definitions.len());
    let writes: Vec<_> = definitions
        .iter()
        .filter(|tool| tool["annotations"]["readOnlyHint"] == false)
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        writes,
        [
            "create_contact",
            "update_contact",
            "send_message",
            "create_appointment",
            "create_opportunity",
            "update_opportunity"
        ]
    );
    for tool in &definitions {
        let name = tool["name"].as_str().unwrap();
        assert!(has_tool(name));
        assert_eq!(
            tool["inputSchema"]["properties"]["location_id"].is_object(),
            name != "list_locations",
            "{name}"
        );
    }
    assert!(!has_tool("delete_contact"));
}

#[test]
fn times_are_sent_as_epoch_milliseconds() {
    assert_eq!(
        epoch_ms("start_time", Some(&json!("2026-12-05T00:00:00Z"))).ok(),
        Some(1_796_428_800_000)
    );
    assert_eq!(
        epoch_ms("start_time", Some(&json!("2026-12-05T00:00:00-05:00"))).ok(),
        Some(1_796_446_800_000)
    );
    assert_eq!(epoch_ms("start_time", Some(&json!(17))).ok(), Some(17));
    assert_eq!(epoch_ms("start_time", Some(&json!("17"))).ok(), Some(17));
    for value in [json!("tomorrow"), json!(1.5), json!(true)] {
        assert!(epoch_ms("start_time", Some(&value)).is_err(), "{value}");
    }
    assert!(epoch_ms("start_time", None).is_err());
}

#[test]
fn bad_input_is_refused_in_the_tools_own_words() {
    for (name, value, message) in [
        (
            "get_contact",
            json!({"contact_id": " "}),
            "contact_id is required",
        ),
        (
            "create_contact",
            json!({"company_name": "Acme"}),
            "one of email, phone, first_name, or last_name is required",
        ),
        (
            "update_contact",
            json!({"contact_id": "c1"}),
            "give at least one field to change",
        ),
        (
            "search_contacts",
            json!({"limit": 101}),
            "limit must be between 1 and 100",
        ),
        (
            "search_contacts",
            json!({"page": 0}),
            "page must be between 1 and 10000",
        ),
        (
            "send_message",
            json!({"contact_id": "c1", "message": "hi"}),
            "type is required",
        ),
        (
            "send_message",
            json!({"contact_id": "c1", "type": "Fax", "message": "hi"}),
            "type must be one of SMS, Email, WhatsApp, IG, FB, Custom, Live_Chat",
        ),
        (
            "list_calendar_events",
            json!({"start_time": 1, "end_time": 2}),
            "one of calendar_id, user_id, or group_id is required",
        ),
        (
            "list_calendar_events",
            json!({"calendar_id": "cal1", "start_time": 1}),
            "end_time is required",
        ),
        (
            "create_appointment",
            json!({"calendar_id": "cal1", "contact_id": "c1", "start_time": "2026-12-05T15:00:00Z", "appointment_status": "maybe"}),
            "appointment_status must be one of new, confirmed",
        ),
        (
            "search_opportunities",
            json!({"status": "closed"}),
            "status must be one of open, won, lost, abandoned, all",
        ),
        (
            "create_opportunity",
            json!({"pipeline_id": "p1", "name": "Deal"}),
            "contact_id is required",
        ),
        (
            "create_opportunity",
            json!({"pipeline_id": "p1", "name": "Deal", "contact_id": "c1", "status": "all"}),
            "status must be one of open, won, lost, abandoned",
        ),
        (
            "update_opportunity",
            json!({"opportunity_id": "o1"}),
            "give at least one field to change",
        ),
    ] {
        assert_eq!(plan_failure(name, value), message, "{name}");
    }
}

#[test]
fn list_locations_trims_highlevels_answer() {
    assert_eq!(
        own_location(
            &json!({"location": {"id": "loc1", "name": "Shop", "timezone": "US/Eastern", "email": "x"}})
        ),
        json!({"locations": [{"id": "loc1", "name": "Shop", "timezone": "US/Eastern"}]})
    );
    assert_eq!(
        installed_locations(&json!({"locations": [
            {"_id": "loc1", "name": "Shop", "address": "1 Example Plaza", "isInstalled": true},
            {"_id": "loc2", "name": "Cafe", "address": null},
        ], "count": 2})),
        json!({"locations": [
            {"id": "loc1", "name": "Shop", "address": "1 Example Plaza"},
            {"id": "loc2", "name": "Cafe", "address": null},
        ]})
    );
    assert_eq!(installed_locations(&json!({})), json!({"locations": []}));
}

#[test]
fn a_refused_mint_means_the_sub_account_never_authorized() {
    for status in [400, 403, 404] {
        let error = RestError::Api {
            service: "HighLevel API",
            status,
            message: "no".into(),
        };
        assert_eq!(
            failed(Err(mint_failure(error, "loc2"))),
            "Sub-account loc2 hasn't authorized this connection; call list_locations"
        );
    }
    assert!(matches!(
        mint_failure(RestError::Unauthorized, "loc2"),
        ToolError::Unauthorized
    ));
}

/// `name` with `args`, on a Location token for loc1, makes exactly this
/// request and returns HighLevel's answer as it came.
async fn check(
    name: &str,
    args: Value,
    verb: &str,
    route: &str,
    query: &[(&str, &str)],
    body: Option<Value>,
) {
    let server = MockServer::start().await;
    let version = if route.starts_with("/conversations") {
        "2021-04-15"
    } else {
        "2021-07-28"
    };
    let mut mock = Mock::given(method(verb))
        .and(path(route))
        .and(header(
            "authorization",
            format!("Bearer {}", location_token()),
        ))
        .and(header("accept", "application/json"))
        .and(header("version", version));
    for (key, value) in query {
        mock = mock.and(query_param(*key, *value));
    }
    if let Some(body) = body {
        mock = mock.and(body_json(body));
    }
    mock.respond_with(ResponseTemplate::new(200).set_body_json(json!({"answer": name})))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, &location_token(), name, args)
            .await
            .unwrap_or_else(|_| panic!("{name} failed")),
        json!({"answer": name})
    );
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1, "{name}");
    assert_eq!(
        requests[0].url.query_pairs().count(),
        query.len(),
        "{name} sent {:?}",
        requests[0].url.query()
    );
    server.verify().await;
}

#[tokio::test]
async fn contact_tools_make_highlevels_requests() {
    check(
        "search_contacts",
        json!({"query": "ada", "page": 2}),
        "POST",
        "/contacts/search",
        &[],
        Some(json!({"locationId": "loc1", "pageLimit": 20, "page": 2, "query": "ada"})),
    )
    .await;
    check(
        "get_contact",
        json!({"contact_id": "c1"}),
        "GET",
        "/contacts/c1",
        &[],
        None,
    )
    .await;
    check(
        "create_contact",
        json!({"first_name": "Ada", "email": "ada@example.com", "company_name": "Acme", "tags": ["vip"], "location_id": "loc1"}),
        "POST",
        "/contacts/",
        &[],
        Some(json!({
            "locationId": "loc1", "firstName": "Ada", "email": "ada@example.com",
            "companyName": "Acme", "tags": ["vip"],
        })),
    )
    .await;
    check(
        "update_contact",
        json!({"contact_id": "c1", "last_name": "Lovelace", "phone": "555-0100"}),
        "PUT",
        "/contacts/c1",
        &[],
        Some(json!({"lastName": "Lovelace", "phone": "555-0100"})),
    )
    .await;
}

#[tokio::test]
async fn conversation_tools_make_highlevels_requests() {
    check(
        "search_conversations",
        json!({"contact_id": "c1", "limit": 5}),
        "GET",
        "/conversations/search",
        &[("locationId", "loc1"), ("contactId", "c1"), ("limit", "5")],
        None,
    )
    .await;
    check(
        "list_messages",
        json!({"conversation_id": "conv1", "last_message_id": "m9"}),
        "GET",
        "/conversations/conv1/messages",
        &[("limit", "20"), ("lastMessageId", "m9")],
        None,
    )
    .await;
    check(
        "send_message",
        json!({"contact_id": "c1", "type": "Email", "message": "hi", "subject": "Hello", "html": "<p>hi</p>"}),
        "POST",
        "/conversations/messages",
        &[],
        Some(json!({
            "type": "Email", "contactId": "c1", "message": "hi",
            "subject": "Hello", "html": "<p>hi</p>",
        })),
    )
    .await;
}

#[tokio::test]
async fn calendar_tools_make_highlevels_requests() {
    check(
        "list_calendars",
        json!({}),
        "GET",
        "/calendars/",
        &[("locationId", "loc1")],
        None,
    )
    .await;
    check(
        "list_calendar_events",
        json!({"calendar_id": "cal1", "start_time": "2026-12-05T00:00:00Z", "end_time": 1_796_515_200_000_i64}),
        "GET",
        "/calendars/events",
        &[
            ("locationId", "loc1"),
            ("calendarId", "cal1"),
            ("startTime", "1796428800000"),
            ("endTime", "1796515200000"),
        ],
        None,
    )
    .await;
    check(
        "create_appointment",
        json!({"calendar_id": "cal1", "contact_id": "c1", "start_time": "2026-12-05T15:00:00Z", "title": "Intro", "appointment_status": "confirmed"}),
        "POST",
        "/calendars/events/appointments",
        &[],
        Some(json!({
            "calendarId": "cal1", "locationId": "loc1", "contactId": "c1",
            "startTime": "2026-12-05T15:00:00Z", "title": "Intro", "appointmentStatus": "confirmed",
        })),
    )
    .await;
}

#[tokio::test]
async fn opportunity_and_user_tools_make_highlevels_requests() {
    check(
        "list_pipelines",
        json!({}),
        "GET",
        "/opportunities/pipelines",
        &[("locationId", "loc1")],
        None,
    )
    .await;
    check(
        "search_opportunities",
        json!({"query": "deal", "pipeline_id": "p1", "status": "open", "contact_id": "c1", "page": 3}),
        "GET",
        "/opportunities/search",
        &[
            ("location_id", "loc1"),
            ("q", "deal"),
            ("pipeline_id", "p1"),
            ("status", "open"),
            ("contact_id", "c1"),
            ("limit", "20"),
            ("page", "3"),
        ],
        None,
    )
    .await;
    check(
        "get_opportunity",
        json!({"opportunity_id": "o1"}),
        "GET",
        "/opportunities/o1",
        &[],
        None,
    )
    .await;
    check(
        "create_opportunity",
        json!({"pipeline_id": "p1", "name": "Deal", "contact_id": "c1", "monetary_value": 1200.5, "assigned_to": "u1"}),
        "POST",
        "/opportunities/",
        &[],
        Some(json!({
            "locationId": "loc1", "pipelineId": "p1", "name": "Deal", "contactId": "c1",
            "status": "open", "monetaryValue": 1200.5, "assignedTo": "u1",
        })),
    )
    .await;
    check(
        "update_opportunity",
        json!({"opportunity_id": "o1", "status": "won", "pipeline_stage_id": "s2"}),
        "PUT",
        "/opportunities/o1",
        &[],
        Some(json!({"status": "won", "pipelineStageId": "s2"})),
    )
    .await;
    check(
        "list_users",
        json!({}),
        "GET",
        "/users/",
        &[("locationId", "loc1")],
        None,
    )
    .await;
}

#[tokio::test]
async fn list_locations_lists_what_the_token_reaches() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/locations/loc1"))
        .and(header(
            "authorization",
            format!("Bearer {}", location_token()),
        ))
        .and(header("version", "2021-07-28"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({"location": {"id": "loc1", "name": "Shop", "timezone": "UTC"}}),
            ),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/oauth/installedLocations"))
        .and(header(
            "authorization",
            format!("Bearer {}", company_token()),
        ))
        .and(query_param("companyId", "co1"))
        .and(query_param("appId", "app1"))
        .and(query_param("isInstalled", "true"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"locations": [{"_id": "loc2", "name": "Cafe", "address": "2 Example Plaza"}]}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, &location_token(), "list_locations", json!({}))
            .await
            .ok(),
        Some(json!({"locations": [{"id": "loc1", "name": "Shop", "timezone": "UTC"}]}))
    );
    assert_eq!(
        run(&server, &company_token(), "list_locations", Value::Null)
            .await
            .ok(),
        Some(json!({"locations": [{"id": "loc2", "name": "Cafe", "address": "2 Example Plaza"}]}))
    );
    server.verify().await;
}

#[tokio::test]
async fn a_company_token_mints_once_and_reuses_the_minted_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/oauth/locationToken"))
        .and(header("authorization", format!("Bearer {}", company_token())))
        .and(header("version", "2021-07-28"))
        .and(body_string_contains("companyId=co1"))
        .and(body_string_contains("locationId=loc2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            json!({"access_token": "minted", "token_type": "Bearer", "expires_in": 86399, "locationId": "loc2"}),
        ))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/calendars/"))
        .and(header("authorization", "Bearer minted"))
        .and(query_param("locationId", "loc2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"calendars": []})))
        .expect(2)
        .mount(&server)
        .await;
    let api = api(&server);
    for _ in 0..2 {
        assert_eq!(
            call(
                &api,
                &company_token(),
                "list_calendars",
                &json!({"location_id": "loc2"})
            )
            .await
            .ok(),
            Some(json!({"calendars": []}))
        );
    }
    server.verify().await;
}

#[tokio::test]
async fn a_mint_highlevel_refuses_or_rejects_says_why() {
    let server = MockServer::start().await;
    Mock::given(path("/oauth/locationToken"))
        .and(body_string_contains("locationId=loc2"))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_json(json!({"statusCode": 403, "message": "Forbidden resource"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/oauth/locationToken"))
        .and(body_string_contains("locationId=loc3"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({"statusCode": 401, "message": "Invalid JWT"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        failed(
            run(
                &server,
                &company_token(),
                "list_users",
                json!({"location_id": "loc2"})
            )
            .await
        ),
        "Sub-account loc2 hasn't authorized this connection; call list_locations"
    );
    assert!(matches!(
        run(
            &server,
            &company_token(),
            "list_users",
            json!({"location_id": "loc3"})
        )
        .await,
        Err(ToolError::Unauthorized)
    ));
    server.verify().await;
}

#[tokio::test]
async fn highlevels_refusals_read_plainly_and_dead_tokens_ask_for_a_refresh() {
    let server = MockServer::start().await;
    Mock::given(path("/contacts/expired"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({"statusCode": 401, "message": "Invalid JWT"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/contacts/scoped"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "statusCode": 401,
            "message": "This authClass type is not allowed to access this scope. Please reach out to the Platform team to get it added.",
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/contacts/limited"))
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "10"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(path("/contacts/missing"))
        .respond_with(
            ResponseTemplate::new(400)
                .set_body_json(json!({"statusCode": 400, "message": "Contact not found"})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let get = |id: &str| json!({"contact_id": id});
    assert!(matches!(
        run(&server, &location_token(), "get_contact", get("expired")).await,
        Err(ToolError::Unauthorized)
    ));
    let scope = failed(run(&server, &location_token(), "get_contact", get("scoped")).await);
    assert!(
        scope.starts_with("HighLevel API returned 401: This authClass type"),
        "{scope}"
    );
    assert!(
        scope.ends_with("(reconnect HighLevel to grant it)"),
        "{scope}"
    );
    assert_eq!(
        failed(run(&server, &location_token(), "get_contact", get("limited")).await),
        "HighLevel API returned 429: rate limited by HighLevel; try again in 10 seconds"
    );
    assert_eq!(
        failed(run(&server, &location_token(), "get_contact", get("missing")).await),
        "HighLevel API returned 400: Contact not found"
    );
    server.verify().await;
}

#[tokio::test]
async fn a_read_highlevel_fails_is_sent_again_and_a_write_once() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(503))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"users": []})))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(503))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, &location_token(), "list_users", json!({}))
            .await
            .ok(),
        Some(json!({"users": []}))
    );
    assert_eq!(
        failed(
            run(
                &server,
                &location_token(),
                "send_message",
                json!({"contact_id": "c1", "type": "SMS", "message": "hi"})
            )
            .await
        ),
        "HighLevel API returned 503: no message; try again"
    );
    server.verify().await;
}

#[tokio::test]
async fn nothing_reaches_highlevel_until_the_call_is_good() {
    let server = MockServer::start().await;
    assert_eq!(
        failed(run(&server, "not-a-jwt", "list_locations", json!({})).await),
        "HighLevel sent a token Connect can't read; reconnect HighLevel"
    );
    assert_eq!(
        failed(run(&server, &company_token(), "list_users", json!({})).await),
        "location_id is required: this connection is an agency's; call list_locations"
    );
    assert_eq!(
        failed(
            run(
                &server,
                &location_token(),
                "list_users",
                json!({"location_id": "loc2"})
            )
            .await
        ),
        "This connection is for sub-account loc1 only"
    );
    assert_eq!(
        failed(
            run(
                &server,
                &company_token(),
                "get_contact",
                json!({"location_id": "loc2"})
            )
            .await
        ),
        "contact_id is required"
    );
    assert_eq!(
        failed(
            run(
                &server,
                &location_token(),
                "search_contacts",
                json!({"limit": 0})
            )
            .await
        ),
        "limit must be between 1 and 100"
    );
    assert!(
        failed(
            run(
                &server,
                &location_token(),
                "get_contact",
                json!({"contact_id": 7})
            )
            .await
        )
        .starts_with("Invalid arguments")
    );
    assert_eq!(
        failed(run(&server, &location_token(), "delete_contact", json!({})).await),
        "Unknown tool"
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}
