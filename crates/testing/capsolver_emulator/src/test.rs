use serde_json::{Value, json};

use crate::{CapsolverEmulator, Outcome, RecognitionScript, RecognitionType};

async fn post(emulator: &CapsolverEmulator, method: &str, body: Value) -> (u16, Value) {
    let response = reqwest::Client::new()
        .post(format!("{}/{method}", emulator.base_url()))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap())
}

async fn create(emulator: &CapsolverEmulator, task_type: &str, site_key: &str) -> (u16, Value) {
    post(
        emulator,
        "createTask",
        json!({
            "clientKey": "key",
            "task": { "type": task_type, "websiteURL": "https://example.com/login", "websiteKey": site_key },
        }),
    )
    .await
}

async fn result(emulator: &CapsolverEmulator, task_id: &str) -> (u16, Value) {
    post(
        emulator,
        "getTaskResult",
        json!({ "clientKey": "key", "taskId": task_id }),
    )
    .await
}

#[tokio::test]
async fn a_recaptcha_task_is_ready_with_a_token_on_its_first_result() {
    let emulator = CapsolverEmulator::start().await.unwrap();

    let (status, created) = create(&emulator, "ReCaptchaV2TaskProxyLess", "site").await;
    assert_eq!(status, 200);
    assert_eq!(created["errorId"], 0);
    let task_id = created["taskId"].as_str().unwrap();

    let (status, polled) = result(&emulator, task_id).await;
    assert_eq!(status, 200);
    assert_eq!(polled["status"], "ready");
    assert_eq!(
        polled["solution"]["gRecaptchaResponse"],
        format!("emulated-token-{task_id}")
    );
    assert_eq!(emulator.polls(task_id), Some(1));
    let tasks = emulator.created_tasks();
    assert_eq!(tasks.len(), 1);
    assert!(tasks[0].client_key_sent);
    assert_eq!(tasks[0].task["websiteKey"], "site");
}

#[tokio::test]
async fn a_turnstile_task_answers_a_turnstile_token_after_processing() {
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("slow", Outcome::ProcessingThenReady { polls: 2 });

    let (_, created) = create(&emulator, "AntiTurnstileTaskProxyLess", "slow").await;
    let task_id = created["taskId"].as_str().unwrap();

    assert_eq!(result(&emulator, task_id).await.1["status"], "processing");
    assert_eq!(result(&emulator, task_id).await.1["status"], "processing");
    let (_, ready) = result(&emulator, task_id).await;
    assert_eq!(ready["status"], "ready");
    assert_eq!(ready["solution"]["type"], "turnstile");
    assert_eq!(
        ready["solution"]["token"],
        format!("emulated-token-{task_id}")
    );
}

#[tokio::test]
async fn scripted_failures_answer_capsolvers_error_codes() {
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("unsolvable", Outcome::Unsolvable);
    emulator.set_outcome("timeout", Outcome::Timeout);
    emulator.set_outcome("limited", Outcome::RateLimited);
    emulator.set_outcome("broke", Outcome::ZeroBalance);

    for (site_key, code) in [
        ("unsolvable", "ERROR_CAPTCHA_UNSOLVABLE"),
        ("timeout", "ERROR_TASK_TIMEOUT"),
    ] {
        let (_, created) = create(&emulator, "ReCaptchaV3TaskProxyLess", site_key).await;
        let (status, polled) = result(&emulator, created["taskId"].as_str().unwrap()).await;
        assert_eq!(status, 400);
        assert_eq!(polled["errorId"], 1);
        assert_eq!(polled["errorCode"], code);
    }
    for (site_key, code) in [
        ("limited", "ERROR_RATE_LIMIT"),
        ("broke", "ERROR_ZERO_BALANCE"),
    ] {
        let (status, created) = create(&emulator, "ReCaptchaV3TaskProxyLess", site_key).await;
        assert_eq!(status, 400);
        assert_eq!(created["errorCode"], code);
    }
    let (_, unsupported) = create(&emulator, "AntiCloudflareTask", "site").await;
    assert_eq!(unsupported["errorCode"], "ERROR_TASK_NOT_SUPPORTED");
    assert_eq!(emulator.created_tasks()[4].task_id, None);
}

#[tokio::test]
async fn the_control_api_scripts_an_outcome() {
    let emulator = CapsolverEmulator::start().await.unwrap();

    let response = reqwest::Client::new()
        .put(format!(
            "{}/_emulator/outcomes/forever",
            emulator.base_url()
        ))
        .json(&json!({ "outcome": "processing" }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 204);

    let (_, created) = create(&emulator, "ReCaptchaV2TaskProxyLess", "forever").await;
    let task_id = created["taskId"].as_str().unwrap();
    assert_eq!(result(&emulator, task_id).await.1["status"], "processing");
    assert_eq!(result(&emulator, task_id).await.1["status"], "processing");

    let tasks: Value = reqwest::get(format!("{}/_emulator/tasks", emulator.base_url()))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(tasks[0]["taskId"], task_id);
    assert_eq!(tasks[0]["clientKeySent"], true);
    assert!(
        !tasks.to_string().contains("\"key\""),
        "the control API returned the clientKey: {tasks}"
    );
    emulator.shutdown().await;
}

async fn recognize(emulator: &CapsolverEmulator, task: Value) -> (u16, Value) {
    post(
        emulator,
        "createTask",
        json!({ "clientKey": "key", "task": task }),
    )
    .await
}

#[tokio::test]
async fn a_recognition_answers_from_create_task_with_a_default_or_scripted_solution() {
    let emulator = CapsolverEmulator::start().await.unwrap();
    let tiles =
        json!({ "type": "ReCaptchaV2Classification", "image": "aW1n", "question": "/m/0k4j" });

    let (status, default) = recognize(&emulator, tiles.clone()).await;
    emulator.set_recognition(
        RecognitionType::RecaptchaClassification,
        RecognitionScript {
            outcome: Outcome::Ready,
            solution: Some(json!({ "type": "single", "hasObject": true, "size": 1 })),
        },
    );
    let (_, single) = recognize(&emulator, tiles).await;
    let (_, rotate) = recognize(
        &emulator,
        json!({ "type": "VisionEngine", "module": "rotate_1", "image": "aW1n", "imageBackground": "Ymc=" }),
    )
    .await;
    let (_, text) = recognize(
        &emulator,
        json!({ "type": "ImageToTextTask", "body": "aW1n" }),
    )
    .await;

    assert_eq!(status, 200);
    assert_eq!(default["status"], "ready");
    assert_eq!(
        default["solution"],
        json!({ "type": "multi", "objects": [0, 4, 8], "size": 3 })
    );
    assert!(default["taskId"].is_string());
    assert_eq!(single["solution"]["hasObject"], true);
    assert_eq!(rotate["solution"], json!({ "angle": 90 }));
    assert_eq!(text["solution"], json!({ "text": "emulated" }));
    assert_eq!(emulator.created_tasks()[0].task["question"], "/m/0k4j");
}

#[tokio::test]
async fn the_control_api_scripts_a_recognition_that_is_polled_for() {
    let emulator = CapsolverEmulator::start().await.unwrap();
    let response = reqwest::Client::new()
        .put(format!(
            "{}/_emulator/recognitions/VisionEngine",
            emulator.base_url()
        ))
        .json(&json!({ "outcome": "processingThenReady", "polls": 1, "solution": { "distance": 137 } }))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 204);

    let (_, created) = recognize(
        &emulator,
        json!({ "type": "VisionEngine", "module": "slider_1", "image": "aW1n", "imageBackground": "Ymc=" }),
    )
    .await;
    let task_id = created["taskId"].as_str().unwrap();

    assert_eq!(created["status"], "processing");
    assert!(created.get("solution").is_none());
    assert_eq!(result(&emulator, task_id).await.1["status"], "processing");
    let (_, ready) = result(&emulator, task_id).await;
    assert_eq!(ready["status"], "ready");
    assert_eq!(ready["solution"], json!({ "distance": 137 }));
}

#[tokio::test]
async fn scripted_recognition_failures_and_bad_tasks_answer_capsolvers_error_codes() {
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_recognition(
        RecognitionType::ImageToText,
        RecognitionScript {
            outcome: Outcome::Unsolvable,
            solution: None,
        },
    );
    emulator.set_recognition(
        RecognitionType::RecaptchaClassification,
        RecognitionScript {
            outcome: Outcome::ZeroBalance,
            solution: None,
        },
    );

    let (status, unsolvable) = recognize(
        &emulator,
        json!({ "type": "ImageToTextTask", "body": "aW1n" }),
    )
    .await;
    let (_, broke) = recognize(
        &emulator,
        json!({ "type": "ReCaptchaV2Classification", "image": "aW1n", "question": "/m/0k4j" }),
    )
    .await;
    let (_, no_image) = recognize(
        &emulator,
        json!({ "type": "VisionEngine", "module": "slider_1" }),
    )
    .await;
    let (_, no_body) = recognize(
        &emulator,
        json!({ "type": "ImageToTextTask", "image": "aW1n" }),
    )
    .await;

    assert_eq!(status, 400);
    assert_eq!(unsolvable["errorCode"], "ERROR_CAPTCHA_UNSOLVABLE");
    assert_eq!(broke["errorCode"], "ERROR_ZERO_BALANCE");
    assert_eq!(no_image["errorCode"], "ERROR_INVALID_TASK_DATA");
    assert_eq!(no_body["errorCode"], "ERROR_INVALID_TASK_DATA");
    assert!(
        emulator
            .created_tasks()
            .iter()
            .all(|task| task.task_id.is_none())
    );
}

#[tokio::test]
async fn a_large_image_is_taken_and_kept_only_as_its_size() {
    let emulator = CapsolverEmulator::start().await.unwrap();
    let image = "A".repeat(3 * 1024 * 1024);

    let (status, created) = recognize(
        &emulator,
        json!({ "type": "ImageToTextTask", "body": image, "module": "common" }),
    )
    .await;

    assert_eq!(status, 200, "{created}");
    assert_eq!(created["solution"]["text"], "emulated");
    let kept = &emulator.created_tasks()[0].task;
    assert_eq!(kept["body"], format!("<{} base64 chars>", 3 * 1024 * 1024));
    assert_eq!(kept["module"], "common");
}

#[tokio::test]
async fn a_proxy_task_needs_its_proxy_and_never_keeps_the_password() {
    let emulator = CapsolverEmulator::start().await.unwrap();

    let (status, refused) = create(&emulator, "ReCaptchaV3EnterpriseTask", "site").await;
    let (_, created) = post(
        &emulator,
        "createTask",
        json!({
            "clientKey": "key",
            "task": {
                "type": "ReCaptchaV2EnterpriseTask",
                "websiteURL": "https://example.com/login",
                "websiteKey": "site",
                "proxyType": "http",
                "proxyAddress": "gate.example",
                "proxyPort": 8000,
                "proxyLogin": "user-session-1",
                "proxyPassword": "proxy-s3cret",
                "userAgent": "Mozilla/5.0 Agent",
            },
        }),
    )
    .await;
    let task_id = created["taskId"].as_str().unwrap();
    let (_, ready) = result(&emulator, task_id).await;

    assert_eq!(status, 400);
    assert_eq!(refused["errorCode"], "ERROR_INVALID_TASK_DATA");
    assert_eq!(ready["status"], "ready");
    let tasks = emulator.created_tasks();
    assert!(!tasks[0].proxy_password_sent);
    assert!(tasks[1].proxy_password_sent);
    assert_eq!(tasks[1].task["proxyLogin"], "user-session-1");
    assert!(tasks[1].task.get("proxyPassword").is_none());
    assert!(
        !serde_json::to_string(&tasks)
            .unwrap()
            .contains("proxy-s3cret")
    );
}
