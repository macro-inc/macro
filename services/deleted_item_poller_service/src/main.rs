#![recursion_limit = "256"]
mod config;
mod context;
mod handler;

use anyhow::Context;
use aws_lambda_events::event::eventbridge::EventBridgeEvent;
use config::Config;
use handler::handler;
use lambda_runtime::{
    Error, LambdaEvent, run, service_fn,
    tracing::{self},
};
use macro_entrypoint::MacroEntrypoint;
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use {
    macro_event_broker_outbound::kafka_event_publisher::KafkaEventPublisher,
    macro_event_broker_outbound::spawner::GlobalSpawner,
};

#[tokio::main]
async fn main() -> Result<(), Error> {
    MacroEntrypoint::default().init();
    tracing::trace!("initiating lambda");

    let config = Config::from_env().context("all necessary env vars should be available")?;

    tracing::trace!("initialized config");

    let macro_event_broker = context::PollerEventBroker::new(
        KafkaEventPublisher::new(config.kafka_brokers.as_ref())
            .context("failed to create kafka event publisher")?,
        GlobalSpawner,
    );

    // We should only ever need 1 connection
    let db = PgPoolOptions::new()
        .min_connections(3)
        .max_connections(3) // We want 1 db connection per dss item (document, project, chat)
        .connect(&config.database_url)
        .await
        .context("could not connect to db")?;

    let document_delete_queue = macro_queues::DocumentDeleteQueue::new();
    let chat_delete_queue = macro_queues::ChatDeleteQueue::new();
    let sqs_client = sqs_client::SQS::new(aws_sdk_sqs::Client::new(
        &macro_aws_config::get_macro_aws_config().await,
    ))
    .document_delete_queue(&document_delete_queue)
    .chat_delete_queue(&chat_delete_queue);

    // The CRM Trash purge holds its transaction's connection while the
    // databases write path plans each batch on another, so it gets its own
    // pool: the other handlers can't leave it waiting with pipelines locked.
    let crm_trash_db = PgPoolOptions::new()
        .max_connections(2)
        .connect(&config.database_url)
        .await
        .context("could not connect to db for the CRM Trash")?;
    let databases = databases_outbound::wiring::build_service(
        crm_trash_db.clone(),
        Arc::new(entity_access_core::service::EntityAccessServiceImpl::new(
            entity_access_outbound::PgAccessRepository::new(crm_trash_db.clone()),
        )),
        databases_outbound::gateway_event_publisher::NoOpTableEventPublisher,
        macro_event_broker.clone(),
    );
    let crm_trash = Arc::new(crm_outbound::crm_trash::CrmTrashPurge::new(
        crm_trash_db,
        databases,
    ));

    let ctx = context::Context {
        db,
        macro_event_broker,
        sqs_client: Arc::new(sqs_client),
        crm_trash,
    };

    let func = service_fn(move |event: LambdaEvent<EventBridgeEvent>| {
        let ctx = ctx.clone();

        async move { handler(ctx, event).await }
    });

    run(func).await
}
