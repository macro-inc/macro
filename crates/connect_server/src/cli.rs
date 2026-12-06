//! The service's subcommands besides serving.

use crate::config::Config;
use connect_connections::domain::oauth::set_redirect_origins as update_redirect_origins;
use connect_core::domain::{Error, models::validate_origin};
use connect_store::{MIGRATOR, PostgresRepository};

/// The key goes to whoever runs the operator API and is stored nowhere here;
/// the hash goes into `CONNECT_OPERATOR_KEY_HASHES`.
pub fn totp_code() -> Result<(), rootcause::Report> {
    let mut secret = zeroize::Zeroizing::new(String::new());
    std::io::stdin().read_line(&mut secret)?;
    let totp = connect_admin::domain::totp::Totp::from_base32(secret.trim())
        .map_err(rootcause::Report::new)?;
    println!("{}", totp.code_at(connect_admin::domain::totp::now_secs()));
    Ok(())
}

pub fn mint_operator_key() {
    let (key, hash) = connect_admin::domain::operator::new_operator_key();
    println!("{}", key.as_str());
    println!("{hash}");
}

/// Creates a customer and prints its first key.
pub fn create_customer<'a>(
    config: &'a Config,
    name: &'a str,
    origins: &'a [String],
) -> impl Future<Output = Result<(), rootcause::Report>> + 'a {
    create_customer_inner(config, name, origins)
}

async fn create_customer_inner(
    config: &Config,
    name: &str,
    origins: &[String],
) -> Result<(), rootcause::Report> {
    for origin in origins {
        validate_origin(origin).map_err(rootcause::Report::new)?;
    }
    let pool = connect_store::pool(&config.database_url).await?;
    MIGRATOR.run(&pool).await?;
    let key = PostgresRepository::new(pool)
        .create_customer_with_origins(name, origins)
        .await
        .map_err(rootcause::Report::new)?;
    println!("{}", key.as_str());
    Ok(())
}

/// Replaces a customer's redirect origins.
pub fn set_redirect_origins<'a>(
    config: &'a Config,
    customer_id: uuid::Uuid,
    origins: &'a [String],
) -> impl Future<Output = Result<(), rootcause::Report>> + 'a {
    set_redirect_origins_inner(config, customer_id, origins)
}

async fn set_redirect_origins_inner(
    config: &Config,
    customer_id: uuid::Uuid,
    origins: &[String],
) -> Result<(), rootcause::Report> {
    for origin in origins {
        validate_origin(origin).map_err(rootcause::Report::new)?;
    }
    let pool = connect_store::pool(&config.database_url).await?;
    MIGRATOR.run(&pool).await?;
    let updated = update_redirect_origins(&PostgresRepository::new(pool), customer_id, origins)
        .await
        .map_err(rootcause::Report::new)?;
    if !updated {
        return Err(rootcause::Report::new(Error::NotFound).into());
    }
    Ok(())
}

/// Prints a new base32 TOTP secret for `CONNECT_ADMIN_TOTP_SECRET`.
pub fn mint_totp_secret() {
    println!(
        "{}",
        connect_admin::domain::totp::Totp::generate_base32().as_str()
    );
}
