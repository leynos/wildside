//! Authenticate the provisioned administrator without writing on the login path.

use std::sync::Arc;

use argon2::password_hash::{PasswordHash, PasswordVerifier};
use argon2::{Argon2, Params};
use async_trait::async_trait;
use diesel::OptionalExtension;
use diesel::sql_types::{Text, Uuid};
use diesel_async::RunQueryDsl;
use tokio::sync::Semaphore;

use crate::domain::ports::LoginService;
use crate::domain::{Error, LoginCredentials, UserId};

use super::pool::DbPool;

#[derive(diesel::QueryableByName)]
struct Account {
    #[diesel(sql_type = Uuid)]
    user_id: uuid::Uuid,
    #[diesel(sql_type = Text)]
    password_hash: String,
}

/// Authenticate against stored credentials, sharing admission across workers.
#[derive(Clone)]
pub struct DieselLoginService {
    pool: DbPool,
    verification: Arc<Semaphore>,
}

impl DieselLoginService {
    /// Build one service per server, for example `DieselLoginService::new(pool)`.
    pub fn new(pool: DbPool) -> Self {
        Self {
            pool,
            verification: Arc::new(Semaphore::new(2)),
        }
    }

    /// Release the connection before scheduling CPU-bound password work.
    async fn lookup(&self, username: &str) -> Result<Account, Error> {
        let mut connection = self
            .pool
            .get()
            .await
            .map_err(|_| Error::service_unavailable("login database unavailable"))?;
        diesel::sql_query(concat!(
            "SELECT c.user_id, c.password_hash FROM user_credentials c ",
            "JOIN users u ON u.id = c.user_id WHERE c.username = $1"
        ))
        .bind::<Text, _>(username)
        .get_result::<Account>(&mut connection)
        .await
        .optional()
        .map_err(|_| Error::internal("login lookup failed"))?
        .ok_or_else(unauthorized)
    }
}

fn unauthorized() -> Error {
    Error::unauthorized("invalid credentials")
}

/// Only accept the profile emitted by the provisioning command. The verifier
/// otherwise honours arbitrary memory and iteration costs from the record.
fn verify(account: Account, credentials: &LoginCredentials) -> Result<UserId, Error> {
    let hash = PasswordHash::new(&account.password_hash).map_err(|_| unauthorized())?;
    let params = Params::try_from(&hash).map_err(|_| unauthorized())?;
    if hash.algorithm.as_str() != "argon2id"
        || hash.version != Some(19)
        || params.m_cost() != Params::DEFAULT_M_COST
        || params.t_cost() != Params::DEFAULT_T_COST
        || params.p_cost() != Params::DEFAULT_P_COST
    {
        return Err(unauthorized());
    }
    Argon2::default()
        .verify_password(credentials.password().as_bytes(), &hash)
        .map_err(|_| unauthorized())?;
    Ok(UserId::from_uuid(account.user_id))
}

#[async_trait]
impl LoginService for DieselLoginService {
    async fn authenticate(&self, credentials: &LoginCredentials) -> Result<UserId, Error> {
        let account = self.lookup(credentials.username()).await?;
        let permit = self
            .verification
            .clone()
            .try_acquire_owned()
            .map_err(|_| Error::service_unavailable("login temporarily busy"))?;
        let credentials = credentials.clone();
        tokio::task::spawn_blocking(move || {
            // Cancellation of the HTTP request cannot release a running job's slot.
            let _permit = permit;
            verify(account, &credentials)
        })
        .await
        .map_err(|_| Error::internal("login verification failed"))?
    }
}
