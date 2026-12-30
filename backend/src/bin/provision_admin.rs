//! Provision the first administrator from operator-only deployment inputs.
//! No HTTP route or server startup hook invokes this command.

use std::env;

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, SaltString};
use backend::outbound::persistence::{DbPool, PoolConfig};
use diesel::sql_types::Text;
use diesel_async::RunQueryDsl;
use rand::{RngCore, rngs::OsRng};
use zeroize::Zeroizing;

#[derive(Debug, thiserror::Error)]
enum ProvisionError {
    #[error("set WILDSIDE_ADMIN_PASSWORD to a non-blank secret of at least 16 characters")]
    Secret,
    #[error("set DATABASE_URL to a migrated database")]
    Database,
    #[error("administrator password hashing failed")]
    Hash,
    #[error("administrator already provisioned")]
    AlreadyProvisioned,
    #[error("administrator provisioning failed")]
    Storage,
}

/// Read the secret without putting it into command-line arguments or errors.
fn operator_secret(
    read: impl Fn(&str) -> Option<String>,
) -> Result<Zeroizing<String>, ProvisionError> {
    read("WILDSIDE_ADMIN_PASSWORD")
        .map(Zeroizing::new)
        .filter(|value| value.trim().chars().count() >= 16)
        .ok_or(ProvisionError::Secret)
}

/// Generate a PHC string with a fresh salt for this invocation.
fn password_hash(secret: &str) -> Result<String, ProvisionError> {
    let mut bytes = [0_u8; 16];
    OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| ProvisionError::Hash)?;
    let salt = SaltString::encode_b64(&bytes).map_err(|_| ProvisionError::Hash)?;
    Argon2::default()
        .hash_password(secret.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|_| ProvisionError::Hash)
}

/// A single PostgreSQL statement is one atomic transaction. A competing
/// insert loses on the primary key and rolls back its fresh profile too.
async fn provision(pool: DbPool, hash: String) -> Result<(), ProvisionError> {
    use diesel::result::{DatabaseErrorKind, Error};

    let mut connection = pool.get().await.map_err(|_| ProvisionError::Storage)?;
    diesel::sql_query(concat!(
        "WITH profile AS (INSERT INTO users (id, display_name) ",
        "VALUES (gen_random_uuid(), 'Administrator') RETURNING id) ",
        "INSERT INTO user_credentials (username, user_id, password_hash) ",
        "SELECT 'admin', id, $1 FROM profile"
    ))
    .bind::<Text, _>(hash)
    .execute(&mut connection)
    .await
    .map_err(|error| match error {
        Error::DatabaseError(DatabaseErrorKind::UniqueViolation, _) => {
            ProvisionError::AlreadyProvisioned
        }
        _ => ProvisionError::Storage,
    })
    .map(|_| ())
}

#[expect(
    clippy::disallowed_methods,
    reason = "operator command composition root reads deployment inputs"
)]
fn process_env(key: &str) -> Option<String> {
    env::var(key).ok()
}

#[tokio::main]
async fn main() -> Result<(), std::io::Error> {
    let secret = operator_secret(process_env).map_err(std::io::Error::other)?;
    let url = process_env("DATABASE_URL")
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| std::io::Error::other(ProvisionError::Database))?;
    let hash = tokio::task::spawn_blocking(move || password_hash(&secret))
        .await
        .map_err(|_| std::io::Error::other(ProvisionError::Hash))?
        .map_err(std::io::Error::other)?;
    let pool = DbPool::new(PoolConfig::new(url).with_max_size(1).with_min_idle(Some(1)))
        .await
        .map_err(|_| std::io::Error::other(ProvisionError::Storage))?;
    provision(pool, hash).await.map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    //! Operator input and salted storage contracts.
    use super::{operator_secret, password_hash};
    use argon2::Argon2;
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    use rstest::rstest;

    #[rstest]
    #[case(None)]
    #[case(Some("                   "))]
    #[case(Some("password"))]
    fn rejects_missing_or_short_secrets(#[case] input: Option<&str>) {
        assert!(
            operator_secret(|_| input.map(str::to_owned)).is_err(),
            "an operator secret is mandatory"
        );
    }

    #[test]
    fn fresh_hashes_verify_the_original_secret() {
        let secret = operator_secret(|key| {
            (key == "WILDSIDE_ADMIN_PASSWORD").then(|| "operator test input".into())
        })
        .expect("valid operator input");
        let hash = password_hash(&secret).expect("hash operator input");
        let second = password_hash(&secret).expect("hash with another salt");
        assert_ne!(hash, second, "each invocation needs a fresh salt");
        let parsed = PasswordHash::new(&hash).expect("stored PHC record");
        assert!(
            Argon2::default()
                .verify_password(secret.as_bytes(), &parsed)
                .is_ok(),
            "hash must verify the supplied secret"
        );
    }
}
