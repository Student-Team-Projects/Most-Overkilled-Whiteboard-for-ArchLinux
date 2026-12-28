//! The DHT bootstrap list: built into the binary from `bootstrap.toml` and extended by the user's
//! config file.

use std::path::{Path, PathBuf};

use serde::Deserialize;

const BUILT_IN: &str = include_str!("../../bootstrap.toml");

/// Network settings read from TOML.
#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize)]
pub struct NetConfig {
    /// Kademlia bootstrap nodes as `/dns4/<host>/udp/<port>/quic-v1/p2p/<id>` or
    /// `/ip4/<ip>/udp/<port>/quic-v1/p2p/<id>` multiaddrs.
    #[serde(default)]
    pub bootstrap: Vec<String>,
}

impl NetConfig {
    /// The settings built into the binary: the public Amino DHT bootstrap nodes.
    #[must_use]
    pub fn built_in() -> Self {
        toml::from_str(BUILT_IN).unwrap_or_default()
    }

    /// The built-in settings, with the bootstrap nodes of the user's config file in front:
    /// `$XDG_CONFIG_HOME/wb/config.toml`, or `~/.config/wb/config.toml`.
    #[must_use]
    pub fn load() -> Self {
        Self::load_from(user_config_file().as_deref())
    }

    /// The built-in settings, with the bootstrap nodes of `user_file` in front. A missing file
    /// adds nothing; an unreadable or malformed one adds nothing and is logged.
    #[must_use]
    pub fn load_from(user_file: Option<&Path>) -> Self {
        let mut config = Self::built_in();
        let Some(path) = user_file.filter(|path| path.exists()) else {
            return config;
        };
        let user = std::fs::read_to_string(path)
            .map_err(|error| error.to_string())
            .and_then(|text| toml::from_str::<Self>(&text).map_err(|error| error.to_string()));
        match user {
            Ok(user) => {
                config.bootstrap.splice(0..0, user.bootstrap);
            }
            Err(error) => log::warn!("{} ignored: {error}", path.display()),
        }
        config
    }
}

fn user_config_file() -> Option<PathBuf> {
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config_dir.join("wb").join("config.toml"))
}
