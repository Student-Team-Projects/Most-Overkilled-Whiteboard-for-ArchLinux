use std::{net::IpAddr, str::FromStr};

use thiserror::Error;

use crate::rendezvous::SessionCode;

/// A validated multiaddr string that identifies a QUIC v1 endpoint.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuicMultiaddr(String);

impl QuicMultiaddr {
    fn parse(value: &str) -> Result<Self, JoinError> {
        let parts: Vec<&str> = value.split('/').skip(1).collect();
        if !value.starts_with('/') || parts.len() < 5 {
            return Err(JoinError::InvalidAddress);
        }
        let valid_host = match parts[0] {
            "ip4" => parts[1].parse::<std::net::Ipv4Addr>().is_ok(),
            "ip6" => parts[1].parse::<std::net::Ipv6Addr>().is_ok(),
            "dns" | "dns4" | "dns6" | "dnsaddr" => !parts[1].is_empty(),
            _ => false,
        };
        let valid_port = parts[2] == "udp" && parts[3].parse::<u16>().is_ok_and(|port| port != 0);
        let valid_quic = parts[4] == "quic-v1";
        let optional_peer = parts.len() == 5 || (parts.len() == 7 && parts[5] == "p2p");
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
    /// invalid, or its endpoint is not a valid QUIC address.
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
        let address = words.next().map(parse_address).transpose()?;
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
    /// The endpoint is not a valid IP socket address or QUIC multiaddr.
    #[error("address must be an IP socket address or QUIC multiaddr")]
    InvalidAddress,
}

fn parse_address(value: &str) -> Result<JoinAddress, JoinError> {
    if value.starts_with('/') {
        return QuicMultiaddr::parse(value).map(JoinAddress::Multiaddr);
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
        IpAddr::V4(ip) => format!("/ip4/{ip}/udp/{port}/quic-v1"),
        IpAddr::V6(ip) => format!("/ip6/{ip}/udp/{port}/quic-v1"),
    };
    QuicMultiaddr::parse(&multiaddr).map(JoinAddress::Multiaddr)
}

fn parse_port(value: &str) -> Result<u16, JoinError> {
    value
        .parse::<u16>()
        .ok()
        .filter(|port| *port != 0)
        .ok_or(JoinError::InvalidAddress)
}
