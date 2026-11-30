use std::net::SocketAddr;
use std::path::PathBuf;

/// The relay's settings, read from the environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// `SRSSLY_LISTEN`, default `0.0.0.0:8080`.
    pub listen: SocketAddr,
    /// `SRSSLY_ORIGIN`, required: the relay's public origin, such as
    /// `https://srssly.purplehatstands.com`. Request signatures cover it,
    /// so it never comes from the `Host` header.
    pub origin: String,
    /// `SRSSLY_DATABASE`, default `srssly-relay.db`.
    pub database: PathBuf,
    /// `SRSSLY_REGISTRATION`: `open` or `closed` (the default).
    pub registration: Registration,
    pub quota: Quota,
}

/// What one account may store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quota {
    /// Records, tombstones included until they're compacted.
    pub records: i64,
    /// Record body bytes.
    pub bytes: i64,
}

impl Default for Quota {
    fn default() -> Self {
        Self {
            records: 50_000,
            bytes: 64 << 20,
        }
    }
}

/// Who may create an account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registration {
    Open,
    Closed,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    fn from_lookup(var: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let listen = var("SRSSLY_LISTEN").unwrap_or_else(|| "0.0.0.0:8080".into());
        let listen = listen
            .parse()
            .map_err(|_| format!("SRSSLY_LISTEN: not an address: {listen}"))?;
        let origin = var("SRSSLY_ORIGIN").ok_or("SRSSLY_ORIGIN is required")?;
        if !origin.starts_with("https://") && !origin.starts_with("http://")
            || origin.ends_with('/')
        {
            return Err(format!(
                "SRSSLY_ORIGIN: expected scheme://host[:port], got {origin}"
            ));
        }
        let database = var("SRSSLY_DATABASE").unwrap_or_else(|| "srssly-relay.db".into());
        let registration = match var("SRSSLY_REGISTRATION").as_deref() {
            Some("open") => Registration::Open,
            Some("closed") | None => Registration::Closed,
            Some(other) => return Err(format!("SRSSLY_REGISTRATION: unknown mode {other}")),
        };
        Ok(Self {
            listen,
            origin,
            database: database.into(),
            registration,
            quota: Quota::default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn parse(vars: &[(&str, &str)]) -> Result<Config, String> {
        let vars: HashMap<_, _> = vars.iter().copied().collect();
        Config::from_lookup(|name| vars.get(name).map(|v| v.to_string()))
    }

    #[test]
    fn defaults() {
        let config = parse(&[("SRSSLY_ORIGIN", "https://srssly.example")]).unwrap();
        assert_eq!(config.listen, "0.0.0.0:8080".parse().unwrap());
        assert_eq!(config.database, PathBuf::from("srssly-relay.db"));
        assert_eq!(config.registration, Registration::Closed);
    }

    #[test]
    fn origin_is_required_and_bare() {
        assert!(parse(&[]).is_err());
        assert!(parse(&[("SRSSLY_ORIGIN", "srssly.example")]).is_err());
        assert!(parse(&[("SRSSLY_ORIGIN", "https://srssly.example/")]).is_err());
        let bad_listen = [
            ("SRSSLY_ORIGIN", "https://srssly.example"),
            ("SRSSLY_LISTEN", "nope"),
        ];
        assert!(parse(&bad_listen).is_err());
        let bad_mode = [
            ("SRSSLY_ORIGIN", "https://srssly.example"),
            ("SRSSLY_REGISTRATION", "sometimes"),
        ];
        assert!(parse(&bad_mode).is_err());
    }
}
