//! Startup configuration, loaded once. Doppler `openbao-provisioner` holds
//! these keys for dev and prd; local stacks get them from `xtask_local`.
use macro_env::Environment;
use macro_env_var::env_vars;

env_vars! {
    /// The KMS key that signs the provisioner's login JWTs: a key ARN, or
    /// (local stacks only) `alias/macro-local-openbao-provisioner-jwt` in LocalStack.
    pub struct OpenbaoProvisionerKmsKeyId;
    /// `iss` of those JWTs, which the vault's `macro-provisioner` mount binds.
    pub struct OpenbaoProvisionerJwtIssuer;
    /// The key callers present in `x-internal-auth-key`. Only the document
    /// storage service holds it, under the same name.
    pub struct OpenbaoProvisionerAuthKey;
}

#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct Config {
    /// KMS key reference.
    pub openbao_provisioner_kms_key_id: OpenbaoProvisionerKmsKeyId,
    /// Login JWT issuer.
    pub openbao_provisioner_jwt_issuer: OpenbaoProvisionerJwtIssuer,
    /// Inbound internal key.
    pub openbao_provisioner_auth_key: OpenbaoProvisionerAuthKey,
    /// The port to listen on.
    #[macro_config_default(8080)]
    pub port: u16,
    /// The environment.
    #[macro_config_default(Environment::new_or_prod())]
    pub environment: Environment,
}
