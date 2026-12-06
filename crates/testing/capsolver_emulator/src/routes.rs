//! The HTTP surface: CapSolver's task API and `/_emulator/`.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{
    CapsolverEmulator, CreatedTask, KEPT_IMAGE_CHARS, KEPT_TASKS, Outcome, RecognitionScript,
    RecognitionType, Task,
};

const TURNSTILE: &str = "AntiTurnstileTaskProxyLess";
/// The token task types the emulator answers; any other that is not a
/// [`RecognitionType`] is `ERROR_TASK_NOT_SUPPORTED`.
const SUPPORTED_TASK_TYPES: &[&str] = &[
    "ReCaptchaV2TaskProxyLess",
    "ReCaptchaV2EnterpriseTaskProxyLess",
    "ReCaptchaV3TaskProxyLess",
    "ReCaptchaV3EnterpriseTaskProxyLess",
    TURNSTILE,
    "ReCaptchaV2EnterpriseTask",
    "ReCaptchaV3EnterpriseTask",
];
/// The task types that solve through the caller's own proxy and need one.
const PROXY_TASK_TYPES: &[&str] = &["ReCaptchaV2EnterpriseTask", "ReCaptchaV3EnterpriseTask"];
/// The separate proxy fields a proxy task needs, the password among them.
const PROXY_FIELDS: &[&str] = &[
    "proxyType",
    "proxyAddress",
    "proxyPort",
    "proxyLogin",
    "proxyPassword",
];
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) CapsolverEmulator/1.0";
/// Largest request: a recognition carries base64 images.
const MAX_REQUEST_BYTES: usize = 8 * 1024 * 1024;

pub(crate) fn router() -> Router<CapsolverEmulator> {
    Router::new()
        .route("/createTask", post(create_task))
        .route("/getTaskResult", post(get_task_result))
        .route("/_emulator/outcomes/{site_key}", put(set_outcome))
        .route("/_emulator/recognitions/{task_type}", put(set_recognition))
        .route("/_emulator/tasks", get(created_tasks))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreateTask {
    #[serde(default)]
    client_key: String,
    task: Value,
}

/// Whether `task` names a whole proxy, in separate fields or as one `proxy`
/// string.
fn has_proxy(task: &Value) -> bool {
    let set = |field: &str| match &task[field] {
        Value::String(value) => !value.is_empty(),
        Value::Number(_) => true,
        _ => false,
    };
    set("proxy") || PROXY_FIELDS.iter().all(|field| set(field))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetTaskResult {
    #[serde(default)]
    client_key: String,
    #[serde(default)]
    task_id: String,
}

/// CapSolver's error body: `errorId` 1, with a 400 (401 for a bad key).
fn error(code: &str) -> Response {
    let status = if code == "ERROR_KEY_DENIED_ACCESS" {
        StatusCode::UNAUTHORIZED
    } else {
        StatusCode::BAD_REQUEST
    };
    let body = json!({ "errorId": 1, "errorCode": code, "errorDescription": code });
    (status, Json(body)).into_response()
}

/// `POST /createTask`: a task id, or the error scripted for the site key or
/// recognition type. A recognition its script makes ready answers its
/// solution at once, as CapSolver does.
async fn create_task(
    State(emulator): State<CapsolverEmulator>,
    Json(request): Json<CreateTask>,
) -> Response {
    let task_type = request.task["type"].as_str().unwrap_or_default().to_owned();
    let recognition = RecognitionType::from_task_type(&task_type);
    let field = |name: &str| request.task[name].as_str().unwrap_or_default();
    let needs_proxy = PROXY_TASK_TYPES.contains(&task_type.as_str());

    let mut state = emulator.state();
    let (outcome, solution) = match recognition {
        Some(recognition) => {
            let script = state
                .recognitions
                .get(&recognition)
                .cloned()
                .unwrap_or_default();
            let solution = script
                .solution
                .unwrap_or_else(|| default_recognition(recognition, field("module")));
            (script.outcome, Some(solution))
        }
        None => (
            state
                .outcomes
                .get(field("websiteKey"))
                .copied()
                .unwrap_or_default(),
            None,
        ),
    };
    let invalid = match recognition {
        Some(RecognitionType::RecaptchaClassification) => {
            field("image").is_empty() || field("question").is_empty()
        }
        Some(RecognitionType::VisionEngine) => {
            field("module").is_empty() || field("image").is_empty()
        }
        Some(RecognitionType::ImageToText) => field("body").is_empty(),
        None => field("websiteKey").is_empty() || field("websiteURL").is_empty(),
    };
    let refusal = if request.client_key.is_empty() {
        Some("ERROR_KEY_DENIED_ACCESS")
    } else if recognition.is_none() && !SUPPORTED_TASK_TYPES.contains(&task_type.as_str()) {
        Some("ERROR_TASK_NOT_SUPPORTED")
    } else if invalid || (needs_proxy && !has_proxy(&request.task)) {
        Some("ERROR_INVALID_TASK_DATA")
    } else if outcome == Outcome::RateLimited {
        Some("ERROR_RATE_LIMIT")
    } else if outcome == Outcome::ZeroBalance {
        Some("ERROR_ZERO_BALANCE")
    } else if recognition.is_some() && outcome == Outcome::Unsolvable {
        Some("ERROR_CAPTCHA_UNSOLVABLE")
    } else {
        None
    };

    let task_id = refusal.is_none().then(|| Uuid::now_v7().to_string());
    if state.created.len() == KEPT_TASKS {
        state.created.remove(0);
    }
    // Like the client key, a proxy password may be a real one: it is never
    // kept, only whether it was sent.
    let mut kept = request.task;
    let proxy_password_sent = kept
        .as_object_mut()
        .and_then(|task| task.remove("proxyPassword"))
        .is_some_and(|password| {
            password
                .as_str()
                .is_some_and(|password| !password.is_empty())
        });
    if let Some(proxy) = kept.get_mut("proxy") {
        *proxy = Value::String("(kept out)".to_owned());
    }
    for image in ["image", "imageBackground", "body"] {
        let chars = kept[image].as_str().map(str::len).unwrap_or_default();
        if chars > KEPT_IMAGE_CHARS {
            kept[image] = Value::String(format!("<{chars} base64 chars>"));
        }
    }
    state.created.push(CreatedTask {
        client_key_sent: !request.client_key.is_empty(),
        proxy_password_sent,
        task: kept,
        task_id: task_id.clone(),
    });
    let (Some(task_id), None) = (task_id, refusal) else {
        return error(refusal.unwrap_or("ERROR_BAD_REQUEST"));
    };

    let solution = solution.unwrap_or_else(|| {
        let token = format!("emulated-token-{task_id}");
        if task_type == TURNSTILE {
            json!({ "token": token, "type": "turnstile", "userAgent": USER_AGENT })
        } else {
            json!({ "gRecaptchaResponse": token, "userAgent": USER_AGENT })
        }
    });
    let ready_now = recognition.is_some() && outcome == Outcome::Ready;
    state.tasks.insert(
        task_id.clone(),
        Task {
            solution: solution.clone(),
            outcome,
            polls: 0,
        },
    );
    if ready_now {
        return Json(json!({
            "errorId": 0,
            "status": "ready",
            "solution": solution,
            "taskId": task_id,
        }))
        .into_response();
    }
    let status = if recognition.is_some() {
        "processing"
    } else {
        "idle"
    };
    Json(json!({
        "errorId": 0,
        "errorCode": "",
        "errorDescription": "",
        "status": status,
        "taskId": task_id,
    }))
    .into_response()
}

/// The answer of a recognition nothing was scripted for.
fn default_recognition(recognition: RecognitionType, module: &str) -> Value {
    match recognition {
        RecognitionType::RecaptchaClassification => {
            json!({ "type": "multi", "objects": [0, 4, 8], "size": 3 })
        }
        RecognitionType::VisionEngine if module.starts_with("rotate") => json!({ "angle": 90 }),
        RecognitionType::VisionEngine => json!({ "distance": 100 }),
        RecognitionType::ImageToText => json!({ "text": "emulated" }),
    }
}

/// `POST /getTaskResult`: the task's state after one more poll.
async fn get_task_result(
    State(emulator): State<CapsolverEmulator>,
    Json(request): Json<GetTaskResult>,
) -> Response {
    if request.client_key.is_empty() {
        return error("ERROR_KEY_DENIED_ACCESS");
    }
    let mut state = emulator.state();
    let Some(task) = state.tasks.get_mut(&request.task_id) else {
        return error("ERROR_TASKID_INVALID");
    };
    task.polls += 1;

    let processing = match task.outcome {
        Outcome::Processing => true,
        Outcome::ProcessingThenReady { polls } => task.polls <= polls,
        Outcome::Unsolvable => {
            let body = json!({
                "errorId": 1,
                "errorCode": "ERROR_CAPTCHA_UNSOLVABLE",
                "errorDescription": "ERROR_CAPTCHA_UNSOLVABLE",
                "status": "failed",
                "taskId": request.task_id,
            });
            return (StatusCode::BAD_REQUEST, Json(body)).into_response();
        }
        Outcome::Timeout => return error("ERROR_TASK_TIMEOUT"),
        Outcome::Ready | Outcome::RateLimited | Outcome::ZeroBalance => false,
    };
    if processing {
        return Json(json!({ "errorId": 0, "status": "processing", "taskId": request.task_id }))
            .into_response();
    }
    Json(json!({
        "errorId": 0,
        "errorCode": null,
        "errorDescription": null,
        "status": "ready",
        "solution": task.solution,
        "taskId": request.task_id,
    }))
    .into_response()
}

/// `PUT /_emulator/outcomes/{site_key}` with an [`Outcome`] body.
async fn set_outcome(
    State(emulator): State<CapsolverEmulator>,
    Path(site_key): Path<String>,
    Json(outcome): Json<Outcome>,
) -> StatusCode {
    emulator.set_outcome(&site_key, outcome);
    StatusCode::NO_CONTENT
}

/// `PUT /_emulator/recognitions/{taskType}` with a [`RecognitionScript`]
/// body; `taskType` is CapSolver's name (`ReCaptchaV2Classification`,
/// `VisionEngine`, `ImageToTextTask`).
async fn set_recognition(
    State(emulator): State<CapsolverEmulator>,
    Path(recognition): Path<RecognitionType>,
    Json(script): Json<RecognitionScript>,
) -> StatusCode {
    emulator.set_recognition(recognition, script);
    StatusCode::NO_CONTENT
}

/// `GET /_emulator/tasks`: the `createTask` requests received.
async fn created_tasks(State(emulator): State<CapsolverEmulator>) -> Json<Vec<CreatedTask>> {
    Json(emulator.created_tasks())
}
