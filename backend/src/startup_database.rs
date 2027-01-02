//! Decide whether the executable may start without persistence.

use std::env::VarError;
use std::io;
use std::net::SocketAddr;

/// Return the database URL, reserving `None` for explicit loopback development.
///
/// For example, `WILDSIDE_DEV_FIXTURES=1` with `HOST=127.0.0.1` and no URL
/// selects fixtures. The caller must bind the same resolved address.
pub(super) fn resolve(
    read: impl Fn(&str) -> Result<String, VarError>,
    address: SocketAddr,
) -> io::Result<Option<String>> {
    let url = match read("DATABASE_URL") {
        Ok(value) => Some(value).filter(|url| !url.trim().is_empty()),
        Err(VarError::NotPresent) => None,
        Err(VarError::NotUnicode(_)) => return Err(invalid("DATABASE_URL must be Unicode")),
    };
    let fixtures = match read("WILDSIDE_DEV_FIXTURES").as_deref() {
        Ok("1") => true,
        Ok("0") | Err(VarError::NotPresent) => false,
        _ => return Err(invalid("WILDSIDE_DEV_FIXTURES must be 0 or 1")),
    };
    match (url, fixtures) {
        (Some(url), false) => Ok(Some(url)),
        (Some(_), true) => Err(invalid(
            "unset WILDSIDE_DEV_FIXTURES when using DATABASE_URL",
        )),
        (None, false) => Err(invalid(
            "DATABASE_URL is required outside development fixture mode",
        )),
        (None, true) if !address.ip().is_loopback() => {
            Err(invalid("WILDSIDE_DEV_FIXTURES requires a loopback HOST"))
        }
        (None, true) => {
            tracing::warn!(%address, "development fixtures enabled without persistence");
            Ok(None)
        }
    }
}

/// Keep rejected configuration values out of the executable's diagnostics.
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    //! Exercise selection independently of pool construction and socket I/O.

    use super::{VarError, resolve};
    use rstest::rstest;

    #[rstest]
    #[case::database(Some("db"), None, "0.0.0.0:80", Ok(Some("db")))]
    #[case::disabled(Some("db"), Some("0"), "127.0.0.1:80", Ok(Some("db")))]
    #[case::conflict(Some("db"), Some("1"), "127.0.0.1:80", Err(()))]
    #[case::opt_in(None, Some("1"), "127.0.0.1:0", Ok(None))]
    #[case::ipv6(Some("  "), Some("1"), "[::1]:8080", Ok(None))]
    #[case::wildcard(None, Some("1"), "[::]:8080", Err(()))]
    #[case::absent(None, None, "127.0.0.1:80", Err(()))]
    #[case::invalid(None, Some("yes"), "127.0.0.1:80", Err(()))]
    fn database_selection(
        #[case] url: Option<&str>,
        #[case] flag: Option<&str>,
        #[case] address: &str,
        #[case] expected: Result<Option<&str>, ()>,
    ) {
        let read = |key: &str| {
            match key {
                "DATABASE_URL" => url,
                "WILDSIDE_DEV_FIXTURES" => flag,
                _ => None,
            }
            .map(str::to_owned)
            .ok_or(VarError::NotPresent)
        };
        let actual = resolve(read, address.parse().expect("valid test socket"));
        assert_eq!(
            actual
                .as_ref()
                .map(|value| value.as_deref())
                .map_err(|_| ()),
            expected,
            "only explicit loopback development may omit the pool"
        );
    }
}
