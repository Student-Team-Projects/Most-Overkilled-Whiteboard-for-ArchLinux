use std::{net::IpAddr, str::FromStr};

use libp2p::{Multiaddr, multiaddr::Protocol};
use thiserror::Error;

use crate::rendezvous::SessionCode;

/// A validated IP/UDP/QUIC v1 endpoint, optionally qualified with a valid peer ID.
///
/// DNS endpoints are unsupported by the M1 transport and are rejected during parsing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuicMultiaddr(String);

impl QuicMultiaddr {
    fn parse(value: &str) -> Result<Self, JoinError> {
        let address = value
            .parse::<Multiaddr>()
            .map_err(|_| JoinError::InvalidAddress)?;
        let mut parts = address.iter();
        let valid_host = matches!(parts.next(), Some(Protocol::Ip4(_) | Protocol::Ip6(_)));
        let valid_port = matches!(parts.next(), Some(Protocol::Udp(port)) if port != 0);
        let valid_quic = matches!(parts.next(), Some(Protocol::QuicV1));
        let optional_peer =
            matches!(parts.next(), None | Some(Protocol::P2p(_))) && parts.next().is_none();
        if !valid_host || !valid_port || !valid_quic || !optional_peer {
            return Err(JoinError::InvalidAddress);
        }
        Ok(Self(value.to_owned()))
    }

    /// Returns the validated multiaddr exactly as supplied.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The optional endpoint supplied to a manual join command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JoinAddress {
    /// A normalized QUIC multiaddr.
    Multiaddr(QuicMultiaddr),
}

impl JoinAddress {
    /// Parses an IP socket address or IP/UDP/QUIC v1 multiaddr.
    ///
    /// Socket addresses such as `192.0.2.1:4001` or `[2001:db8::1]:4001` are
    /// normalized to QUIC multiaddrs such as `/ip4/192.0.2.1/udp/4001/quic-v1`.
    /// Multiaddrs may also include a valid peer ID after `/p2p/`.
    ///
    /// # Errors
    ///
    /// Returns `JoinError::InvalidAddress` if the value is not a supported address.
    pub fn parse(value: &str) -> Result<Self, JoinError> {
        if value.starts_with('/') {
            return QuicMultiaddr::parse(value).map(Self::Multiaddr);
        }
        let (host, port) = if let Some(bracketed) = value.strip_prefix('[') {
            let (host, port) = bracketed
                .split_once("]:")
                .ok_or(JoinError::InvalidAddress)?;
            let ip = IpAddr::from_str(host).map_err(|_| JoinError::InvalidAddress)?;
            if !ip.is_ipv6() {
                return Err(JoinError::InvalidAddress);
            }
            (ip, parse_port(port)?)
        } else {
            let (host, port) = value.split_once(':').ok_or(JoinError::InvalidAddress)?;
            let ip = IpAddr::from_str(host).map_err(|_| JoinError::InvalidAddress)?;
            if !ip.is_ipv4() {
                return Err(JoinError::InvalidAddress);
            }
            (ip, parse_port(port)?)
        };
        let multiaddr = match host {
            IpAddr::V4(ip) => QuicMultiaddr(format!("/ip4/{ip}/udp/{port}/quic-v1")),
            IpAddr::V6(ip) => QuicMultiaddr(format!("/ip6/{ip}/udp/{port}/quic-v1")),
        };
        Ok(Self::Multiaddr(multiaddr))
    }
}

/// Parsed `join <code> [ip:port | multiaddr]` command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JoinCommand {
    session_code: SessionCode,
    address: Option<JoinAddress>,
}

impl JoinCommand {
    /// Parses a complete join command, requiring a code and allowing one endpoint.
    ///
    /// # Errors
    ///
    /// Returns a typed error if the command is malformed, its code is missing or
    /// invalid, or its endpoint is not an IP/UDP/QUIC v1 address with a nonzero port
    /// and an optional valid peer ID. DNS endpoints return `JoinError::InvalidAddress`.
    pub fn parse(input: &str) -> Result<Self, JoinError> {
        let mut words = input.split_whitespace();
        let Some(command) = words.next() else {
            return Err(JoinError::MissingCode);
        };
        if command != "join" {
            return Err(JoinError::InvalidCommand);
        }
        let code = words.next().ok_or(JoinError::MissingCode)?;
        let session_code = SessionCode::new(code).map_err(|_| JoinError::InvalidCode)?;
        let address = words.next().map(JoinAddress::parse).transpose()?;
        if words.next().is_some() {
            return Err(JoinError::InvalidCommand);
        }
        Ok(Self {
            session_code,
            address,
        })
    }

    /// Returns the redacted session-code value for rendezvous lookup.
    #[must_use]
    pub fn session_code(&self) -> &SessionCode {
        &self.session_code
    }

    /// Returns the optional normalized QUIC endpoint.
    #[must_use]
    pub fn address(&self) -> Option<&JoinAddress> {
        self.address.as_ref()
    }
}

/// Why a manual join command could not be parsed.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum JoinError {
    /// The command did not include a session code.
    #[error("join requires a session code")]
    MissingCode,
    /// The command name or number of arguments is invalid.
    #[error("expected: join <code> [ip:port | multiaddr]")]
    InvalidCommand,
    /// The provided code is empty or contains whitespace.
    #[error("session code must be non-empty and contain no whitespace")]
    InvalidCode,
    /// The endpoint is not an IP socket address or IP/UDP/QUIC v1 multiaddr.
    /// DNS endpoints are unsupported and return this error too.
    #[error("address must be an IP socket address or IP/UDP/QUIC v1 multiaddr")]
    InvalidAddress,
}

fn parse_port(value: &str) -> Result<u16, JoinError> {
    value
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or(JoinError::InvalidAddress)
}
