use std::sync::Arc;

use bots::outbound::pg_bots_repo::PgBotsRepo;
use documents::outbound::pg_document_repo::PgDocumentRepo;
use macro_sha_count_client::Redis;

use crate::config::Config;

#[derive(Clone)]
pub struct Context {
    pub db: sqlx::Pool<sqlx::Postgres>,
    pub documents: Arc<PgDocumentRepo<PgBotsRepo>>,
    pub s3_client: Arc<s3_client::S3>,
    pub lambda_client: Arc<lambda_client::Lambda>,
    pub redis_client: Arc<Redis>,
    pub sqs_client: Arc<sqs_client::SQS>,
    pub config: Config,
}
