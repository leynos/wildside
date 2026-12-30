//! Explicitly seed credentials only in suites exercising persisted sessions.
//! The migrated template and every other database remain unprovisioned.

use argon2::Argon2;
use argon2::password_hash::{PasswordHasher, SaltString};
use postgres::{Client, NoTls};

/// Attach the test password to an already seeded profile in an isolated clone.
///
/// For example, `seed(&db.database_url, FIXTURE_AUTH_ID)?` enables the
/// existing session flow for that profile alone.
pub fn seed(url: &str, user: &str) -> Result<(), String> {
    let id = uuid::Uuid::parse_str(user).map_err(|error| error.to_string())?;
    let salt = SaltString::encode_b64(b"isolated fixture").map_err(|error| error.to_string())?;
    let hash = Argon2::default()
        .hash_password(b"password", &salt)
        .map_err(|error| error.to_string())?
        .to_string();
    let mut client = Client::connect(url, NoTls).map_err(|_| "fixture connection failed")?;
    client.execute(
        "INSERT INTO user_credentials (username, user_id, password_hash) VALUES ('admin', $1, $2)",
        &[&id, &hash],
    ).map_err(|_| "fixture credential insertion failed")?;
    Ok(())
}
