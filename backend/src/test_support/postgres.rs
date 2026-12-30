//! Map the integration runner's settings to pgtestkit's explicit bootstrap API.
//! The library owns worker staging, sharing, retries and cleanup.

use std::sync::Arc;
use std::time::Duration;

use color_eyre::eyre::eyre;
use ortho_config::{EnvSource, MapEnv};
use pgtestkit::fixtures::{injected_env, shared_cluster_handle_with_config_in};
use pgtestkit::{BootstrapError, BootstrapResult, ClusterHandle, PgEnvCfg, TestBootstrapConfig};

const TEST_PASSWORD: &str = "wildside_embedded_test";
const RELEASES: &str = "https://github.com/theseus-rs/postgresql-binaries";

/// Reject non-Unicode inputs without including their contents in diagnostics.
fn setting(env: &MapEnv, name: &str) -> BootstrapResult<Option<String>> {
    env.get(name)
        .map(|value| {
            value
                .into_string()
                .map_err(|_| BootstrapError::from(eyre!("{name} must be a Unicode value")))
        })
        .transpose()
}

/// Retain pgtestkit's normal file and PG_* precedence. The explicit path
/// additionally needs the staged worker, release mirror and shutdown timeout.
fn config(env: &MapEnv) -> BootstrapResult<TestBootstrapConfig> {
    let mut settings = PgEnvCfg::load_with_env(Arc::new(env.clone()))?;
    settings
        .password
        .get_or_insert_with(|| TEST_PASSWORD.to_owned());
    let releases = setting(env, "POSTGRESQL_RELEASES_URL")?.unwrap_or_else(|| RELEASES.to_owned());
    let mut config = TestBootstrapConfig::new(settings).with_releases_url(releases);
    if let Some(worker) = setting(env, "PG_EMBEDDED_WORKER")? {
        config = config.with_worker_binary(worker);
    }
    if let Some(value) = setting(env, "PG_SHUTDOWN_TIMEOUT_SECS")? {
        let seconds = value.trim().parse::<u64>().map_err(|_| {
            BootstrapError::from(eyre!("PG_SHUTDOWN_TIMEOUT_SECS must be an integer"))
        })?;
        config = config.with_shutdown_timeout(Duration::from_secs(seconds));
    }
    Ok(config)
}

/// Get the test process's shared cluster using a read-only environment snapshot.
///
/// # Errors
///
/// Returns configuration, worker discovery and bootstrap failures to the suite.
///
/// # Examples
///
/// ```no_run
/// # fn example() -> pgtestkit::BootstrapResult<()> {
/// let cluster = backend::test_support::postgres::shared_cluster_handle()?;
/// assert!(cluster.database_exists("postgres")?, "the maintenance database is required");
/// # Ok(())
/// # }
/// ```
pub fn shared_cluster_handle() -> BootstrapResult<&'static ClusterHandle> {
    let env = injected_env();
    shared_cluster_handle_with_config_in(config(&env)?, env)
}

#[cfg(test)]
mod tests {
    //! Keep discovery off the host and verify the actual constructor inputs.

    use super::{BootstrapResult, MapEnv, RELEASES, TEST_PASSWORD, config};
    use rstest::rstest;
    use std::time::Duration;

    #[rstest]
    #[case::defaults(None, None)]
    #[case::custom(Some("test value"), Some("https://mirror.invalid/releases"))]
    #[case::password_only(Some("test override"), None)]
    #[case::mirror_only(None, Some("https://mirror.invalid/releases"))]
    fn resolves_bootstrap_inputs(
        #[case] password: Option<&str>,
        #[case] releases: Option<&str>,
    ) -> BootstrapResult<()> {
        let directory = tempfile::tempdir().map_err(color_eyre::Report::from)?;
        let mut env = MapEnv::new().with_current_dir(directory.path());
        for key in ["HOME", "XDG_CONFIG_HOME", "XDG_CONFIG_DIRS"] {
            env.insert(key, directory.path());
        }
        if let Some(password) = password {
            env.insert("PG_PASSWORD", password);
        }
        if let Some(releases) = releases {
            env.insert("POSTGRESQL_RELEASES_URL", releases);
        }
        env.insert("PG_EMBEDDED_WORKER", "/staged/pg_worker");
        env.insert("PG_SHUTDOWN_TIMEOUT_SECS", " 42 ");
        env.insert("PG_MAX_CONNECTIONS", "40");
        let resolved = config(&env)?;
        assert!(
            resolved.cfg().password.as_deref() == Some(password.unwrap_or(TEST_PASSWORD)),
            "explicit password must win over the disposable default"
        );
        assert_eq!(
            resolved.releases_url(),
            Some(releases.unwrap_or(RELEASES)),
            "release mirror must reach bootstrap"
        );
        assert_eq!(
            resolved.worker_binary().map(|path| path.as_str()),
            Some("/staged/pg_worker"),
            "preserve worker staging"
        );
        assert_eq!(
            resolved.shutdown_timeout(),
            Some(Duration::from_secs(42)),
            "preserve shutdown policy"
        );
        assert_eq!(
            resolved.cfg().max_connections,
            Some(40),
            "preserve pgtestkit configuration"
        );
        Ok(())
    }
}
