//! The `google_forms` connector's tools, over Google's Forms REST API. The
//! Forms API can't list forms, so `list_forms` asks Drive for them, by
//! metadata only.

use chrono::DateTime;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolError;
use crate::outbound::google_rest::GoogleRestApi;

const FORM_MIME_TYPE: &str = "application/vnd.google-apps.form";

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "list_forms"
            | "get_form"
            | "list_responses"
            | "get_response"
            | "create_form"
            | "batch_update_form"
            | "set_publish_settings"
    )
}

fn tool(
    name: &str,
    title: &str,
    description: &str,
    input: Value,
    read: bool,
    destructive: bool,
    idempotent: bool,
) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": read,
            "destructiveHint": destructive,
            "idempotentHint": idempotent,
            "openWorldHint": true,
        },
    })
}

fn form_id_schema() -> Value {
    json!({"type": "string", "description": "Form ID, as in docs.google.com/forms/d/<formId>/edit."})
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "list_forms",
            "List forms",
            "List the forms in the user's Drive, newest change first. query matches the form's name.",
            json!({"type": "object", "properties": {
                "query": {"type": "string", "description": "Text the form's name contains."},
                "pageSize": {"type": "integer", "minimum": 1, "maximum": 100, "description": "Results per page (default 50)."},
                "pageToken": {"type": "string", "description": "Token for the next page."},
            }}),
            true,
            false,
            true,
        ),
        tool(
            "get_form",
            "Get form",
            "Get a form: title, description, settings, publish state, and every item with its question IDs.",
            json!({"type": "object", "required": ["formId"], "properties": {
                "formId": form_id_schema(),
            }}),
            true,
            false,
            true,
        ),
        tool(
            "list_responses",
            "List responses",
            "List a form's responses. Answers are keyed by question ID; get_form names the questions.",
            json!({"type": "object", "required": ["formId"], "properties": {
                "formId": form_id_schema(),
                "submittedAfter": {"type": "string", "format": "date-time", "description": "Only responses submitted after this RFC 3339 time."},
                "pageSize": {"type": "integer", "minimum": 1, "maximum": 5000, "description": "Results per page (default 100)."},
                "pageToken": {"type": "string", "description": "Token for the next page."},
            }}),
            true,
            false,
            true,
        ),
        tool(
            "get_response",
            "Get response",
            "Get one response to a form.",
            json!({"type": "object", "required": ["formId", "responseId"], "properties": {
                "formId": form_id_schema(),
                "responseId": {"type": "string", "description": "Response ID."},
            }}),
            true,
            false,
            true,
        ),
        tool(
            "create_form",
            "Create form",
            "Create an empty form with a title. Add questions with batch_update_form; a new form may start unpublished, so publish it with set_publish_settings.",
            json!({"type": "object", "required": ["title"], "properties": {
                "title": {"type": "string", "description": "Title responders see."},
                "documentTitle": {"type": "string", "description": "File name in Drive (default: the title)."},
            }}),
            false,
            false,
            false,
        ),
        tool(
            "batch_update_form",
            "Update form",
            "Apply Forms API batchUpdate requests in order, all or none: createItem, updateItem, moveItem, deleteItem, updateFormInfo, updateSettings. Returns the updated form.",
            json!({"type": "object", "required": ["formId", "requests"], "properties": {
                "formId": form_id_schema(),
                "requests": {"type": "array", "minItems": 1, "items": {"type": "object"}, "description": "Request objects as in forms.batchUpdate, e.g. {\"createItem\": {\"item\": {...}, \"location\": {\"index\": 0}}}."},
                "requiredRevisionId": {"type": "string", "description": "Fail if the form changed since this revision."},
            }}),
            false,
            true,
            false,
        ),
        tool(
            "set_publish_settings",
            "Set publish settings",
            "Publish or unpublish a form, and open or close it to responses.",
            json!({"type": "object", "required": ["formId", "isPublished"], "properties": {
                "formId": form_id_schema(),
                "isPublished": {"type": "boolean"},
                "isAcceptingResponses": {"type": "boolean", "description": "Default: the same as isPublished."},
            }}),
            false,
            false,
            true,
        ),
    ]
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListFormsArgs {
    query: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormArgs {
    form_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListResponsesArgs {
    form_id: String,
    submitted_after: Option<String>,
    page_size: Option<u32>,
    page_token: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResponseArgs {
    form_id: String,
    response_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateFormArgs {
    title: String,
    document_title: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BatchUpdateArgs {
    form_id: String,
    requests: Vec<Value>,
    required_revision_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PublishArgs {
    form_id: String,
    is_published: bool,
    is_accepting_responses: Option<bool>,
}

fn arguments<T: serde::de::DeserializeOwned>(value: &Value) -> Result<T, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

fn required<'a>(name: &str, value: &'a str) -> Result<&'a str, ToolError> {
    if value.trim().is_empty() {
        Err(ToolError::Failed(format!("{name} is required")))
    } else {
        Ok(value)
    }
}

fn page_size(value: Option<u32>, default: u32, max: u32) -> Result<String, ToolError> {
    let value = value.unwrap_or(default);
    if !(1..=max).contains(&value) {
        return Err(ToolError::Failed(format!(
            "pageSize must be between 1 and {max}"
        )));
    }
    Ok(value.to_string())
}

/// Drive's query language quotes with `'` and escapes with `\`.
fn drive_string(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

fn form_file(raw: &Value) -> Value {
    json!({
        "formId": raw["id"],
        "name": raw["name"],
        "modifiedTime": raw["modifiedTime"],
        "createdTime": raw["createdTime"],
        "webViewLink": raw["webViewLink"],
    })
}

pub async fn call(
    forms: &GoogleRestApi,
    drive: &GoogleRestApi,
    token: &str,
    name: &str,
    arguments_value: &Value,
) -> Result<Value, ToolError> {
    match name {
        "list_forms" => {
            let args: ListFormsArgs = arguments(arguments_value)?;
            let size = page_size(args.page_size, 50, 100)?;
            let mut q = format!("mimeType = '{FORM_MIME_TYPE}' and trashed = false");
            if let Some(text) = args.query.as_deref().filter(|text| !text.trim().is_empty()) {
                q.push_str(&format!(" and name contains '{}'", drive_string(text)));
            }
            let mut query = vec![
                ("q", q.as_str()),
                ("pageSize", size.as_str()),
                ("orderBy", "modifiedTime desc"),
                (
                    "fields",
                    "nextPageToken,files(id,name,modifiedTime,createdTime,webViewLink)",
                ),
            ];
            if let Some(page_token) = args.page_token.as_deref() {
                query.push(("pageToken", page_token));
            }
            let raw = drive.get_json(token, &["files"], &query).await?;
            let files = raw["files"]
                .as_array()
                .map(|files| files.iter().map(form_file).collect::<Vec<_>>())
                .unwrap_or_default();
            let mut output = json!({"forms": files});
            if let Some(next) = raw.get("nextPageToken") {
                output["nextPageToken"] = next.clone();
            }
            Ok(output)
        }
        "get_form" => {
            let args: FormArgs = arguments(arguments_value)?;
            required("formId", &args.form_id)?;
            Ok(forms
                .get_json(token, &["forms", &args.form_id], &[])
                .await?)
        }
        "list_responses" => {
            let args: ListResponsesArgs = arguments(arguments_value)?;
            required("formId", &args.form_id)?;
            let size = page_size(args.page_size, 100, 5000)?;
            let filter = match args.submitted_after.as_deref() {
                Some(value) => {
                    DateTime::parse_from_rfc3339(value).map_err(|_| {
                        ToolError::Failed("submittedAfter must be RFC 3339".to_owned())
                    })?;
                    Some(format!("timestamp > {value}"))
                }
                None => None,
            };
            let mut query = vec![("pageSize", size.as_str())];
            if let Some(filter) = filter.as_deref() {
                query.push(("filter", filter));
            }
            if let Some(page_token) = args.page_token.as_deref() {
                query.push(("pageToken", page_token));
            }
            let raw = forms
                .get_json(token, &["forms", &args.form_id, "responses"], &query)
                .await?;
            let mut output =
                json!({"responses": raw.get("responses").cloned().unwrap_or(json!([]))});
            if let Some(next) = raw.get("nextPageToken") {
                output["nextPageToken"] = next.clone();
            }
            Ok(output)
        }
        "get_response" => {
            let args: ResponseArgs = arguments(arguments_value)?;
            required("formId", &args.form_id)?;
            required("responseId", &args.response_id)?;
            Ok(forms
                .get_json(
                    token,
                    &["forms", &args.form_id, "responses", &args.response_id],
                    &[],
                )
                .await?)
        }
        "create_form" => {
            let args: CreateFormArgs = arguments(arguments_value)?;
            required("title", &args.title)?;
            let mut info = json!({"title": args.title});
            if let Some(document_title) = args.document_title {
                info["documentTitle"] = json!(document_title);
            }
            Ok(forms
                .post_json(token, &["forms"], &[], &json!({"info": info}))
                .await?)
        }
        "batch_update_form" => {
            let args: BatchUpdateArgs = arguments(arguments_value)?;
            required("formId", &args.form_id)?;
            if args.requests.is_empty() {
                return Err(ToolError::Failed("requests is required".to_owned()));
            }
            let mut body = json!({"requests": args.requests, "includeFormInResponse": true});
            if let Some(revision) = args.required_revision_id {
                body["writeControl"] = json!({"requiredRevisionId": revision});
            }
            let raw = forms
                .post_json(
                    token,
                    &["forms", &format!("{}:batchUpdate", args.form_id)],
                    &[],
                    &body,
                )
                .await?;
            Ok(json!({"form": raw["form"], "replies": raw["replies"]}))
        }
        "set_publish_settings" => {
            let args: PublishArgs = arguments(arguments_value)?;
            required("formId", &args.form_id)?;
            let accepting = args.is_accepting_responses.unwrap_or(args.is_published);
            if accepting && !args.is_published {
                return Err(ToolError::Failed(
                    "An unpublished form can't accept responses".to_owned(),
                ));
            }
            Ok(forms
                .post_json(
                    token,
                    &["forms", &format!("{}:setPublishSettings", args.form_id)],
                    &[],
                    &json!({
                        "publishSettings": {"publishState": {
                            "isPublished": args.is_published,
                            "isAcceptingResponses": accepting,
                        }},
                        "updateMask": "publishState",
                    }),
                )
                .await?)
        }
        _ => Err(ToolError::Failed("Unknown tool".to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde_json::json;
    use url::Url;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_json, method, path, query_param},
    };

    use super::{call, has_tool, tools};
    use crate::{
        mcp::api_connector::ToolError,
        outbound::google_rest::{GoogleApis, GoogleRestApi},
    };

    fn apis(server: &MockServer) -> (GoogleRestApi, GoogleRestApi) {
        let apis = GoogleApis::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap();
        (apis.forms, apis.drive)
    }

    async fn run(server: &MockServer, name: &str, args: serde_json::Value) -> serde_json::Value {
        let (forms, drive) = apis(server);
        call(&forms, &drive, "token", name, &args)
            .await
            .unwrap_or_else(|_| panic!("{name} failed"))
    }

    #[test]
    fn tool_names_are_unique_and_dispatch_agrees() {
        let definitions = tools();
        let names: HashSet<_> = definitions
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(definitions.len(), 7);
        assert_eq!(names.len(), definitions.len());
        for name in names {
            assert!(has_tool(name));
        }
        assert!(!has_tool("delete_form"));
    }

    #[tokio::test]
    async fn list_forms_asks_drive_for_forms_by_name_with_quotes_escaped() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/drive/v3/files"))
            .and(query_param(
                "q",
                "mimeType = 'application/vnd.google-apps.form' and trashed = false and name contains 'Bob\\'s'",
            ))
            .and(query_param("pageSize", "10"))
            .and(query_param("orderBy", "modifiedTime desc"))
            .and(query_param("pageToken", "next"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "files": [{"id": "f1", "name": "Bob's survey", "modifiedTime": "2026-11-11T00:00:00Z",
                    "createdTime": "2026-11-10T00:00:00Z", "webViewLink": "https://docs.google.com/forms/d/f1/edit"}],
                "nextPageToken": "later",
            })))
            .expect(1)
            .mount(&server)
            .await;
        let result = run(
            &server,
            "list_forms",
            json!({"query": "Bob's", "pageSize": 10, "pageToken": "next"}),
        )
        .await;
        assert_eq!(
            result,
            json!({"forms": [{"formId": "f1", "name": "Bob's survey", "modifiedTime": "2026-11-11T00:00:00Z",
                "createdTime": "2026-11-10T00:00:00Z", "webViewLink": "https://docs.google.com/forms/d/f1/edit"}],
                "nextPageToken": "later"})
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn reads_use_forms_paths_and_filters() {
        let server = MockServer::start().await;
        let form = json!({"formId": "f1", "info": {"title": "Survey"}, "items": []});
        Mock::given(method("GET"))
            .and(path("/v1/forms/f1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(form.clone()))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(&server, "get_form", json!({"formId": "f1"})).await,
            form
        );

        Mock::given(method("GET"))
            .and(path("/v1/forms/f1/responses"))
            .and(query_param("pageSize", "100"))
            .and(query_param("filter", "timestamp > 2026-11-01T00:00:00Z"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "responses": [{"responseId": "r1", "answers": {}}], "nextPageToken": "p2",
            })))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(
                &server,
                "list_responses",
                json!({"formId": "f1", "submittedAfter": "2026-11-01T00:00:00Z"})
            )
            .await,
            json!({"responses": [{"responseId": "r1", "answers": {}}], "nextPageToken": "p2"})
        );

        Mock::given(method("GET"))
            .and(path("/v1/forms/f2/responses"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(&server, "list_responses", json!({"formId": "f2"})).await,
            json!({"responses": []})
        );

        Mock::given(method("GET"))
            .and(path("/v1/forms/f1/responses/r1"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"responseId": "r1"})))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(
                &server,
                "get_response",
                json!({"formId": "f1", "responseId": "r1"})
            )
            .await,
            json!({"responseId": "r1"})
        );
        server.verify().await;
    }

    #[tokio::test]
    async fn writes_send_google_bodies() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/v1/forms"))
            .and(body_json(
                json!({"info": {"title": "Survey", "documentTitle": "survey file"}}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"formId": "f1"})))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(
                &server,
                "create_form",
                json!({"title": "Survey", "documentTitle": "survey file"})
            )
            .await,
            json!({"formId": "f1"})
        );

        let request =
            json!({"updateFormInfo": {"info": {"description": "d"}, "updateMask": "description"}});
        Mock::given(method("POST"))
            .and(path("/v1/forms/f1:batchUpdate"))
            .and(body_json(json!({
                "requests": [request], "includeFormInResponse": true,
                "writeControl": {"requiredRevisionId": "rev"},
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "form": {"formId": "f1"}, "replies": [{}], "writeControl": {},
            })))
            .expect(1)
            .mount(&server)
            .await;
        assert_eq!(
            run(
                &server,
                "batch_update_form",
                json!({"formId": "f1", "requests": [request], "requiredRevisionId": "rev"})
            )
            .await,
            json!({"form": {"formId": "f1"}, "replies": [{}]})
        );

        Mock::given(method("POST"))
            .and(path("/v1/forms/f1:setPublishSettings"))
            .and(body_json(json!({
                "publishSettings": {"publishState": {"isPublished": true, "isAcceptingResponses": true}},
                "updateMask": "publishState",
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"formId": "f1"})))
            .expect(1)
            .mount(&server)
            .await;
        run(
            &server,
            "set_publish_settings",
            json!({"formId": "f1", "isPublished": true}),
        )
        .await;
        server.verify().await;
    }

    #[tokio::test]
    async fn bad_arguments_fail_before_http_and_google_errors_pass_through() {
        let server = MockServer::start().await;
        let (forms, drive) = apis(&server);
        for (name, args, argument) in [
            ("get_form", json!({"formId": " "}), "formId"),
            ("get_response", json!({"formId": "f"}), "responseId"),
            ("create_form", json!({}), "title"),
            (
                "batch_update_form",
                json!({"formId": "f", "requests": []}),
                "requests",
            ),
            ("list_forms", json!({"pageSize": 101}), "pageSize"),
            (
                "list_responses",
                json!({"formId": "f", "submittedAfter": "today"}),
                "submittedAfter",
            ),
            (
                "set_publish_settings",
                json!({"formId": "f", "isPublished": false, "isAcceptingResponses": true}),
                "unpublished",
            ),
        ] {
            match call(&forms, &drive, "token", name, &args).await {
                Err(ToolError::Failed(message)) => assert!(message.contains(argument), "{message}"),
                _ => panic!("expected invalid argument for {name}"),
            }
        }
        assert!(server.received_requests().await.unwrap().is_empty());

        Mock::given(method("GET"))
            .and(path("/v1/forms/f"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&server)
            .await;
        assert!(matches!(
            call(&forms, &drive, "token", "get_form", &json!({"formId": "f"})).await,
            Err(ToolError::Unauthorized)
        ));

        Mock::given(method("GET"))
            .and(path("/v1/forms/gone"))
            .respond_with(
                ResponseTemplate::new(404).set_body_json(
                    json!({"error": {"message": "Requested entity was not found."}}),
                ),
            )
            .expect(1)
            .mount(&server)
            .await;
        match call(
            &forms,
            &drive,
            "token",
            "get_form",
            &json!({"formId": "gone"}),
        )
        .await
        {
            Err(ToolError::Failed(message)) => assert!(message.contains("not found"), "{message}"),
            _ => panic!("expected Google's error"),
        }
        server.verify().await;
    }
}
