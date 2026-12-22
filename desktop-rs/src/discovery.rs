//! Lets the phone find this computer without typing an address.

use mdns_sd::{ServiceDaemon, ServiceInfo};
use std::net::Ipv4Addr;

const SERVICE: &str = "_openmic._udp.local.";

/// Announced for as long as it exists.
pub struct Advertiser {
    daemon: ServiceDaemon,
    name: String,
}

impl Advertiser {
    pub fn start(port: u16, address: Ipv4Addr) -> Result<Self, String> {
        let host = gethostname::gethostname().to_string_lossy().into_owned();
        let label = host.split('.').next().unwrap_or("computer");
        let info = ServiceInfo::new(
            SERVICE,
            &format!("OpenMic on {label}"),
            &format!("{label}.local."),
            std::net::IpAddr::V4(address),
            port,
            None,
        )
        .map_err(|e| e.to_string())?;
        let name = info.get_fullname().to_owned();
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        daemon.register(info).map_err(|e| e.to_string())?;
        Ok(Self { daemon, name })
    }
}

impl Drop for Advertiser {
    fn drop(&mut self) {
        if let Ok(done) = self.daemon.unregister(&self.name) {
            let _ = done.recv_timeout(std::time::Duration::from_millis(500));
        }
        let _ = self.daemon.shutdown();
    }
}
