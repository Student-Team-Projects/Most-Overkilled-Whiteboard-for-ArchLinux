use wb_net::join::{JoinAddress, JoinCommand};

pub fn multiaddr(command: &JoinCommand) -> Option<&str> {
    match command.address()? {
        JoinAddress::Multiaddr(address) => Some(address.as_str()),
    }
}
