use anyhow::Context;
use datastore_env_vars::DatabaseUrl;
use macro_auth::InternalApiKey;
pub use macro_env::Environment;
use macro_env_var::env_vars;

env_vars! {
    pub struct StaticFileServiceDynamodbTableName;
    pub struct StaticStorageBucket;
}

#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// self explanatory
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
    /// port (8080)
    #[macro_config_default(8080)]
    pub port: usize,
    /// the tablename of the metadata table
    pub static_file_service_dynamodb_table_name: StaticFileServiceDynamodbTableName,
    /// s3 storage bucket
    pub static_storage_bucket: StaticStorageBucket,
    /// Internal API key
    pub internal_api_key: InternalApiKey,
    /// MacroDB, read only for the user API key lookup: the files stay in
    /// DynamoDB and S3.
    pub database_url: DatabaseUrl,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        macro_config::ConfigLoader::load::<Config>()
            .context("failed to load static file service config")
    }
}
