//! Dynamic discovery of XREAL glasses USB Ethernet links by USB vendor ID (`3318`),
//! plus an event-driven Linux netlink watcher so the daemon stays idle (0% CPU) when unplugged.

use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::net::Ipv4Addr;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use tokio::io::unix::AsyncFd;

pub const XREAL_USB_VENDOR: &str = "3318";
pub const DEFAULT_IMU_PORT: u16 = 52998;
pub const DEFAULT_CONTROL_PORT: u16 = 52999;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct XrealLink {
    pub interface: String,
    pub driver: String,
    pub vendor_id: String,
    pub product_id: String,
    pub product: String,
    pub local_ip: Ipv4Addr,
    pub peer_ip: Ipv4Addr,
    pub port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct UsbNetDevice {
    interface: String,
    driver: String,
    vendor_id: String,
    product_id: String,
    product: String,
}

/// Discover all currently configured XREAL USB Ethernet interfaces that have an IPv4 address.
/// Sorted by preference: `cdc_ncm` first (typically 169.254.2.x -> 169.254.2.1), then `cdc_ether`.
pub fn discover_links(port: u16) -> Vec<XrealLink> {
    let usb_devs = scan_usb_net_devices(Path::new("/sys/class/net"), XREAL_USB_VENDOR);
    if usb_devs.is_empty() {
        return Vec::new();
    }

    let ipv4_map = get_interface_ipv4s();
    let gateways = read_route_gateways(Path::new("/proc/net/route"));

    let mut links = Vec::new();
    for dev in usb_devs {
        let Some(addrs) = ipv4_map.get(&dev.interface) else {
            continue;
        };
        for &local_ip in addrs {
            if let Some(peer_ip) = infer_peer_ip(local_ip, gateways.get(&dev.interface).copied()) {
                links.push(XrealLink {
                    interface: dev.interface.clone(),
                    driver: dev.driver.clone(),
                    vendor_id: dev.vendor_id.clone(),
                    product_id: dev.product_id.clone(),
                    product: dev.product.clone(),
                    local_ip,
                    peer_ip,
                    port,
                });
            }
        }
    }

    links.sort_by(|a, b| {
        driver_priority(&a.driver)
            .cmp(&driver_priority(&b.driver))
            .then_with(|| a.interface.cmp(&b.interface))
    });
    links
}

/// Returns true if any network interface belonging to USB vendor `3318` exists in sysfs,
/// even if NetworkManager has not yet assigned an IPv4 address.
pub fn is_xreal_usb_net_present() -> bool {
    !scan_usb_net_devices(Path::new("/sys/class/net"), XREAL_USB_VENDOR).is_empty()
}

fn driver_priority(driver: &str) -> u8 {
    match driver {
        "cdc_ncm" => 0,
        "cdc_ether" => 1,
        "rndis_host" => 2,
        _ => 3,
    }
}

fn scan_usb_net_devices(sys_net: &Path, target_vendor: &str) -> Vec<UsbNetDevice> {
    let Ok(entries) = fs::read_dir(sys_net) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    for entry in entries.flatten() {
        let iface = entry.file_name().to_string_lossy().into_owned();
        let dev_link = entry.path().join("device");
        let Ok(dev_real) = fs::canonicalize(&dev_link) else {
            continue;
        };

        let Some(usb_root) = find_usb_vendor_dir(&dev_real, target_vendor) else {
            continue;
        };

        let vendor_id = read_trimmed(usb_root.join("idVendor")).unwrap_or_default();
        let product_id = read_trimmed(usb_root.join("idProduct")).unwrap_or_default();
        let product = read_trimmed(usb_root.join("product")).unwrap_or_else(|| "XREAL".to_string());
        let driver = fs::read_link(dev_link.join("driver"))
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_else(|| "unknown".to_string());

        found.push(UsbNetDevice {
            interface: iface,
            driver,
            vendor_id: vendor_id.to_lowercase(),
            product_id: product_id.to_lowercase(),
            product,
        });
    }
    found
}

/// Walk up from a sysfs interface directory to find the parent USB device with matching `idVendor`.
fn find_usb_vendor_dir(start: &Path, target_vendor: &str) -> Option<PathBuf> {
    let mut cur = Some(start);
    for _ in 0..6 {
        let dir = cur?;
        if let Some(vendor) = read_trimmed(dir.join("idVendor")) {
            if vendor.eq_ignore_ascii_case(target_vendor) {
                return Some(dir.to_path_buf());
            }
            // Hit a different USB device's vendor file; stop ascending.
            return None;
        }
        cur = dir.parent();
    }
    None
}

fn read_trimmed(path: PathBuf) -> Option<String> {
    fs::read_to_string(path).ok().map(|s| s.trim().to_string())
}

/// Derive the glasses' peer IP from the local interface IPv4 address (and optional route gateway).
/// On XREAL One / 1S, host gets `169.254.2.10` (or `169.254.1.10`) and glasses sit at `.1`.
pub fn infer_peer_ip(local_ip: Ipv4Addr, gateway: Option<Ipv4Addr>) -> Option<Ipv4Addr> {
    if let Some(gw) = gateway {
        if !gw.is_unspecified() && gw != local_ip {
            return Some(gw);
        }
    }
    let octets = local_ip.octets();
    if octets[3] == 1 {
        return None;
    }
    Some(Ipv4Addr::new(octets[0], octets[1], octets[2], 1))
}

/// Read non-zero IPv4 gateways per interface from `/proc/net/route`.
fn read_route_gateways(path: &Path) -> HashMap<String, Ipv4Addr> {
    let Ok(text) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    parse_proc_net_route(&text)
}

fn parse_proc_net_route(text: &str) -> HashMap<String, Ipv4Addr> {
    let mut out = HashMap::new();
    for line in text.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 3 {
            continue;
        }
        let iface = cols[0];
        if let Ok(gw_raw) = u32::from_str_radix(cols[2], 16) {
            if gw_raw != 0 {
                // Linux /proc/net/route stores IPv4 addresses in host-endian uint32 representing network bytes.
                let gw = Ipv4Addr::from(gw_raw.to_ne_bytes());
                out.entry(iface.to_string()).or_insert(gw);
            }
        }
    }
    out
}

/// Query all IPv4 addresses assigned to local network interfaces via `getifaddrs(3)`.
fn get_interface_ipv4s() -> HashMap<String, Vec<Ipv4Addr>> {
    let mut map: HashMap<String, Vec<Ipv4Addr>> = HashMap::new();
    unsafe {
        let mut ifap: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut ifap) != 0 {
            return map;
        }
        let mut cur = ifap;
        while !cur.is_null() {
            let ifa = &*cur;
            if !ifa.ifa_name.is_null() && !ifa.ifa_addr.is_null() {
                let family = (*ifa.ifa_addr).sa_family as i32;
                if family == libc::AF_INET {
                    let sin = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                    let ip = Ipv4Addr::from(u32::from_be(sin.sin_addr.s_addr));
                    let name = std::ffi::CStr::from_ptr(ifa.ifa_name)
                        .to_string_lossy()
                        .into_owned();
                    map.entry(name).or_default().push(ip);
                }
            }
            cur = ifa.ifa_next;
        }
        libc::freeifaddrs(ifap);
    }
    map
}

/// Event-driven Linux `NETLINK_ROUTE` monitor subscribed to link & IPv4 address changes.
/// Parks in `epoll` with zero wakeups while the glasses are unplugged.
pub struct NetlinkWatcher {
    inner: Option<AsyncFd<OwnedFd>>,
}

impl NetlinkWatcher {
    pub fn new() -> Self {
        match open_netlink_route() {
            // SAFETY: `fd` is an exclusively owned `OwnedFd` that remains open for the
            // lifetime of the `AsyncFd` wrapper.
            Ok(fd) => match unsafe { AsyncFd::register(fd) } {
                Ok(async_fd) => Self {
                    inner: Some(async_fd),
                },
                Err(_) => Self { inner: None },
            },
            Err(_) => Self { inner: None },
        }
    }

    /// Sleep asynchronously until any network link or IPv4 address event occurs.
    pub async fn wait_event(&self) {
        let Some(async_fd) = &self.inner else {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            return;
        };

        loop {
            let Ok(mut guard) = async_fd.readable().await else {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                return;
            };

            // Drain all queued netlink datagrams so we coalesce bursts cleanly.
            let mut got_any = false;
            let mut buf = [0u8; 4096];
            loop {
                let n = unsafe {
                    libc::recv(
                        async_fd.get_ref().as_raw_fd(),
                        buf.as_mut_ptr() as *mut libc::c_void,
                        buf.len(),
                        libc::MSG_DONTWAIT,
                    )
                };
                if n > 0 {
                    got_any = true;
                } else {
                    let err = io::Error::last_os_error();
                    if err.kind() == io::ErrorKind::WouldBlock {
                        guard.clear_ready();
                    }
                    break;
                }
            }

            if got_any {
                return;
            }
        }
    }
}

impl Default for NetlinkWatcher {
    fn default() -> Self {
        Self::new()
    }
}

fn open_netlink_route() -> io::Result<OwnedFd> {
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_NONBLOCK | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    let owned = unsafe { OwnedFd::from_raw_fd(fd) };

    let mut addr: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    addr.nl_family = libc::AF_NETLINK as u16;
    addr.nl_pid = 0;
    addr.nl_groups = (libc::RTMGRP_LINK | libc::RTMGRP_IPV4_IFADDR) as u32;

    let rc = unsafe {
        libc::bind(
            owned.as_raw_fd(),
            &addr as *const libc::sockaddr_nl as *const libc::sockaddr,
            std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    };
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_peer_ip_from_link_local_address() {
        assert_eq!(
            infer_peer_ip(Ipv4Addr::new(169, 254, 2, 10), None),
            Some(Ipv4Addr::new(169, 254, 2, 1))
        );
        assert_eq!(
            infer_peer_ip(Ipv4Addr::new(169, 254, 1, 10), None),
            Some(Ipv4Addr::new(169, 254, 1, 1))
        );
        // Explicit gateway takes precedence
        assert_eq!(
            infer_peer_ip(
                Ipv4Addr::new(169, 254, 2, 10),
                Some(Ipv4Addr::new(169, 254, 2, 254))
            ),
            Some(Ipv4Addr::new(169, 254, 2, 254))
        );
    }

    #[test]
    fn parses_proc_net_route_gateways() {
        // 169.254.2.1 in little-endian hex (on aarch64/x86_64): 0102FEA9
        let sample = "\
Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT
wlan0\t00000000\t0100A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0
enu1i1\t0002FEA9\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0
enu1i1\t00000000\t0102FEA9\t0003\t0\t0\t100\t00000000\t0\t0\t0
";
        let gws = parse_proc_net_route(sample);
        assert_eq!(gws.get("enu1i1"), Some(&Ipv4Addr::new(169, 254, 2, 1)));
        assert_eq!(gws.get("wlan0"), Some(&Ipv4Addr::new(192, 168, 0, 1)));
    }

    #[test]
    fn prefers_cdc_ncm_over_cdc_ether() {
        assert!(driver_priority("cdc_ncm") < driver_priority("cdc_ether"));
    }

    #[tokio::test]
    async fn netlink_watcher_opens_without_root() {
        let watcher = NetlinkWatcher::new();
        assert!(watcher.inner.is_some());
    }
}
