//! The booking management AI tools against the in-memory scheduling service.
#![cfg(feature = "ai_tools")]

use calendar_scheduling_core::testing::*;
use std::sync::Arc;
use uuid::Uuid;

#[tokio::test]
async fn management_tools_read_save_and_reject_stale_or_unauthorized_writes() {
    use ai_toolset::{RequestContext, ToolSet};
    use calendar_scheduling_inbound::toolset::{
        BookingManagementToolContext, booking_management_toolset,
    };
    use serde_json::json;
    let service = Arc::new(TestService::new(
        Arc::new(Memory::default()),
        Arc::new(Calendar::default()),
        Members,
    ));
    let team = Some(Uuid::now_v7());
    service.save("admin", team, profile(team)).await.unwrap();
    let context = BookingManagementToolContext {
        service: service.clone(),
        public_origin: String::new(),
    };
    let tools = booking_management_toolset();
    let request =
        || RequestContext::new(serde_json::from_value(json!("macro|host@example.com")).unwrap());
    // A personal read does not depend on externally supplied actor IDs.
    let personal = tools
        .try_tool_call(
            context.clone(),
            request(),
            "ReadBookingSettings",
            &json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(personal["profile"]["revision"], 0);
    assert!(
        personal["pageUrl"]
            .as_str()
            .unwrap()
            .starts_with("/app/book/")
    );
    let mut changed = personal["profile"].clone();
    changed["name"] = json!("My new booking page");
    assert!(
        tools
            .try_tool_call(
                context.clone(),
                request(),
                "UpdateBookingSettings",
                &json!({"profile": changed, "userConfirmation": " "})
            )
            .await
            .unwrap()
            .is_err()
    );
    let saved = tools
        .try_tool_call(
            context.clone(),
            request(),
            "UpdateBookingSettings",
            &json!({"profile": changed, "userConfirmation": "Yes, save those settings."}),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(saved["profile"]["name"], "My new booking page");
    assert_eq!(saved["profile"]["revision"], 1);
    assert!(
        tools
            .try_tool_call(
                context.clone(),
                request(),
                "UpdateBookingSettings",
                &json!({"profile": personal["profile"], "userConfirmation": "Yes, save those settings."})
            )
            .await
            .unwrap()
            .is_err()
    );
    assert!(
        tools
            .try_tool_call(
                context,
                request(),
                "ReadBookingSettings",
                &json!({"teamId": team})
            )
            .await
            .unwrap()
            .is_err()
    );
}
