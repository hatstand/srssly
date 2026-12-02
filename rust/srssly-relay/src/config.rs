use std::net::SocketAddr;
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use ipnet::IpNet;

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
    /// Comma-separated addresses or networks (`172.18.0.0/16`) whose
    /// `X-Forwarded-For` names the client.
    #[arg(long, env = "SRSSLY_TRUSTED_PROXIES", value_delimiter = ',', value_parser = parse_net)]
    pub trusted_proxies: Vec<IpNet>,
    /// The web client's built files, served at `/` when set.
    #[arg(long, env = "SRSSLY_WEB_DIR")]
    pub web_dir: Option<PathBuf>,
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
    /// Each sign-up needs a token from `srssly-relay invite`.
    Invite,
    Closed,
}

fn parse_origin(origin: &str) -> Result<String, String> {
    if !origin.starts_with("https://") && !origin.starts_with("http://") || origin.ends_with('/') {
        return Err("expected scheme://host[:port]".into());
    }
    Ok(origin.into())
}

/// A network, or a lone address as a /32 or /128.
fn parse_net(p: &str) -> Result<IpNet, String> {
    let p = p.trim();
    p.parse()
        .or_else(|_| p.parse::<std::net::IpAddr>().map(IpNet::from))
        .map_err(|_| "expected an address or network".into())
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
        assert_eq!(config.trusted_proxies, []);
        assert_eq!(config.web_dir, None);
        let proxies = [
            "--origin",
            "https://srssly.example",
            "--trusted-proxies",
            "172.18.0.0/16, ::1",
        ];
        let proxies = parse(&proxies).unwrap().trusted_proxies;
        assert_eq!(
            proxies,
            ["172.18.0.0/16".parse().unwrap(), "::1/128".parse().unwrap()]
        );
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
