use ai_toolset::{RequestContext, ToolSet};
use skills_core::service::SkillServiceImpl;
use skills_core::service::test::{FakeLister, FakeReader, FakeSearcher, skill, user};

use super::{SkillToolContext, skill_toolset};

#[tokio::test]
async fn discovery_and_reading_work_through_json_tool_dispatch() {
    let id = uuid::Uuid::from_u128(1);
    let service = SkillServiceImpl::new(
        FakeSearcher::unused(),
        FakeLister::returning(vec![skill(1, "Review code", Some(100))]),
        FakeReader::skill(),
    );
    let context = SkillToolContext::new(service);
    let tools = skill_toolset();
    let listed = tools
        .try_tool_call(
            context.clone(),
            RequestContext::new(user()),
            "ListSkills",
            &serde_json::json!({}),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(listed["results"][0]["documentId"], id.to_string());
    let args = serde_json::json!({"documentId": listed["results"][0]["documentId"]});
    let read = tools
        .try_tool_call(
            context.clone(),
            RequestContext::new(user()),
            "ReadSkill",
            &args,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read["name"], "Review code");
    assert_eq!(read["content"], "# Review\n\nFollow every step.\n");
    assert!(
        tools
            .try_tool_call(
                context,
                RequestContext::new(user()),
                "ReadSkill",
                &serde_json::json!({"documentId":"invalid"})
            )
            .await
            .is_err()
    );
}
