use ai_tool_annotations::{ToolAnnotated, ToolAnnotations, ToolKind};
use ai_toolset::{
    AsyncTool, AsyncToolCollection, RequestContext, ServiceContext, ToolResult, ToolSet,
};
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
#[schemars(description = "Read a supplied metadata value.")]
struct LeafTool {
    value: u32,
}

impl ToolAnnotated for LeafTool {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Read metadata");
}

#[derive(Deserialize, JsonSchema)]
#[schemars(description = "Update a supplied metadata value.")]
struct FrameworkTool {
    value: u32,
}

impl ai_toolset::ToolAnnotated for FrameworkTool {
    const ANNOTATIONS: ai_toolset::ToolAnnotations =
        ai_toolset::ToolAnnotations::destructive("Update metadata");
}

#[async_trait::async_trait]
impl AsyncTool<()> for LeafTool {
    type Output = u32;

    async fn call(&self, _: ServiceContext<()>, _: RequestContext) -> ToolResult<u32> {
        Ok(self.value)
    }
}

#[async_trait::async_trait]
impl AsyncTool<()> for FrameworkTool {
    type Output = u32;

    async fn call(&self, _: ServiceContext<()>, _: RequestContext) -> ToolResult<u32> {
        Ok(self.value)
    }
}

#[test]
fn both_paths_share_the_same_trait_and_value_types() {
    fn framework_bound<T: ai_toolset::ToolAnnotated>() -> ToolAnnotations {
        T::ANNOTATIONS
    }
    fn leaf_bound<T: ToolAnnotated>() -> ai_toolset::ToolAnnotations {
        T::ANNOTATIONS
    }

    let read: ai_toolset::ToolAnnotations = framework_bound::<LeafTool>();
    let write: ToolAnnotations = leaf_bound::<FrameworkTool>();
    let kind: ai_toolset::ToolKind = ToolKind::ReadOnly;
    assert_eq!(read.kind, kind);
    assert_eq!(write.kind, ToolKind::Destructive);
}

#[tokio::test]
async fn leaf_annotations_register_and_retain_user_execution_gating() {
    let tools = AsyncToolCollection::new()
        .add_tool::<LeafTool, ()>()
        .add_user_tool::<FrameworkTool, ()>();
    assert_eq!(tools.tools["LeafTool"].annotations, LeafTool::ANNOTATIONS);
    assert_eq!(
        tools.tools["FrameworkTool"].annotations,
        FrameworkTool::ANNOTATIONS
    );
    let context = RequestContext::new(
        macro_user_id::user_id::MacroUserIdStr::try_from_email("probe@example.test").unwrap(),
    );
    let input = serde_json::json!({"value": 7});
    let read = tools
        .dispatch_tool_call((), context.clone(), "LeafTool", &input)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(read, serde_json::json!(7));
    let pending = tools
        .dispatch_tool_call((), context.clone(), "FrameworkTool", &input)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(pending, serde_json::json!("PendingUserExecution"));
    let approved = tools
        .try_user_tool_call((), context, "FrameworkTool", &input)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::to_value(approved).unwrap(),
        serde_json::json!({"UserAction": 7})
    );
}
