use std::net::SocketAddr;
use std::path::PathBuf;

use clap::{Args, ValueEnum};

/// The relay's settings, from flags or the `SRSSLY_*` environment.
#[derive(Args, Clone, Debug, PartialEq, Eq)]
pub struct Config {
    #[arg(long, env = "SRSSLY_LISTEN", default_value = "0.0.0.0:8080")]
    pub listen: SocketAddr,
    /// The relay's public origin, such as `https://srssly.purplehatstands.com`.
    /// Request signatures cover it, so it never comes from the `Host` header.
    #[arg(long, env = "SRSSLY_ORIGIN", value_parser = parse_origin)]
    pub origin: String,
    #[arg(long, env = "SRSSLY_DATABASE", default_value = "srssly-relay.db")]
    pub database: PathBuf,
    /// Who may create an account.
    #[arg(long, env = "SRSSLY_REGISTRATION", value_enum, default_value_t = Registration::Closed)]
    pub registration: Registration,
    #[arg(skip)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Registration {
    Open,
    Closed,
}

fn parse_origin(origin: &str) -> Result<String, String> {
    if !origin.starts_with("https://") && !origin.starts_with("http://") || origin.ends_with('/') {
        return Err("expected scheme://host[:port]".into());
    }
    Ok(origin.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        config: Config,
    }

    fn parse(args: &[&str]) -> Result<Config, clap::Error> {
        let args = ["srssly-relay"].iter().chain(args);
        Cli::try_parse_from(args).map(|c| c.config)
    }

    #[test]
    fn defaults() {
        let config = parse(&["--origin", "https://srssly.example"]).unwrap();
        assert_eq!(config.listen, "0.0.0.0:8080".parse().unwrap());
        assert_eq!(config.database, PathBuf::from("srssly-relay.db"));
        assert_eq!(config.registration, Registration::Closed);
    }

    #[test]
    fn origin_is_required_and_bare() {
        assert!(parse(&[]).is_err());
        assert!(parse(&["--origin", "srssly.example"]).is_err());
        assert!(parse(&["--origin", "https://srssly.example/"]).is_err());
        let origin = ["--origin", "https://srssly.example"];
        assert!(parse(&[&origin[..], &["--listen", "nope"]].concat()).is_err());
        assert!(parse(&[&origin[..], &["--registration", "sometimes"]].concat()).is_err());
    }
}
