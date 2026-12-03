//! Composition of image generation with static file uploads and reference-image reads.
use super::{ToolDocumentService, ToolDocumentToolContext, ToolEntityAccessService};
use std::sync::Arc;

macro_env_var::env_var! {
    /// Static file bucket, used only with local AWS.
    pub struct StaticStorageBucket;
}

macro_env_var::env_var! {
    /// Internal service authentication for static file uploads.
    struct InternalApiKey;
}

/// Reference photos resolved by their owning domains.
pub type ToolImageReferenceReader =
    image_generation_outbound::references::AttachmentImageReferenceReader<
        documents::inbound::attachment::DocumentAttachmentService<
            ToolDocumentService,
            ToolEntityAccessService,
        >,
        static_file_inbound::attachment::StaticFileAttachmentService<
            static_file_outbound::CdnStaticFileRepo,
        >,
    >;

/// Image generation service composed with the static file upload capability.
pub type ToolImageGenerationService = image_generation_core::service::ImageGenerationServiceImpl<
    image_generation_outbound::static_files::StaticFileImageStore,
    ToolImageReferenceReader,
>;

/// Image-generation context shared by all AI hosts.
pub type ToolImageGenerationToolContext =
    image_generation_inbound::toolset::ImageGenerationToolContext<ToolImageGenerationService>;

/// Compose static file uploads and document reference reads for image generation.
pub fn build_image_generation_tool_context(
    documents: &ToolDocumentToolContext,
    generator: Arc<dyn image_generation_core::ports::ImageGenerator>,
    recorder: Arc<dyn ai_usage_core::UsageRecorder>,
) -> anyhow::Result<ToolImageGenerationToolContext> {
    // Local service URLs address the API container, while public file bytes
    // live in the static-file bucket. Providers receive bytes from this reader.
    let cdn_base = if let Some(local_aws) = macro_aws_config::LocalAwsUrl::new() {
        format!(
            "{}/{}",
            local_aws.as_ref().trim_end_matches('/'),
            StaticStorageBucket::new()?.as_ref(),
        )
    } else {
        static_file_service_url::StaticFileServiceUrl::new()?.to_string()
    };
    let storage = static_file_service_client::StaticFileServiceClient::new(
        InternalApiKey::new()?.to_string(),
        static_file_service_url::StaticFileServiceUrl::new()?.to_string(),
    );
    Ok(build_with_cdn(
        documents, generator, recorder, cdn_base, storage,
    ))
}

fn build_with_cdn(
    documents: &ToolDocumentToolContext,
    generator: Arc<dyn image_generation_core::ports::ImageGenerator>,
    recorder: Arc<dyn ai_usage_core::UsageRecorder>,
    cdn_base: String,
    storage: static_file_service_client::StaticFileServiceClient,
) -> ToolImageGenerationToolContext {
    let references = image_generation_outbound::references::AttachmentImageReferenceReader::new(
        documents::inbound::attachment::DocumentAttachmentService::new(
            documents.service.clone(),
            documents.entity_access_service.clone(),
            documents.lexical_client.clone(),
        ),
        static_file_inbound::attachment::StaticFileAttachmentService::new(Arc::new(
            static_file_outbound::CdnStaticFileRepo::new(cdn_base),
        )),
    );
    image_generation_inbound::toolset::ImageGenerationToolContext::new(
        image_generation_core::service::ImageGenerationServiceImpl::new(
            generator,
            image_generation_outbound::static_files::StaticFileImageStore::new(storage),
            Arc::new(
                image_generation_outbound::lexical::LexicalImageMarkdownComposer::new(
                    documents.lexical_client.clone(),
                ),
            ),
            recorder,
        )
        .with_reference_reader(references),
        documents.actor,
    )
}

/// Test context with an explicitly unconfigured image provider.
#[cfg(any(test, feature = "test-support"))]
pub fn build_image_generation_tool_context_test(
    documents: &ToolDocumentToolContext,
) -> ToolImageGenerationToolContext {
    build_with_cdn(
        documents,
        Arc::new(image_generation_core::ports::UnconfiguredImageGenerator),
        Arc::new(ai_usage_core::NoOpUsageRecorder),
        "https://static.example.test".to_string(),
        static_file_service_client::StaticFileServiceClient::new(
            "test-key".to_string(),
            "https://static.example.test".to_string(),
        ),
    )
}
