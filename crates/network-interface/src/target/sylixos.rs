use std::collections::HashMap;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::slice::from_raw_parts;

use libc::{
    if_nametoindex, sockaddr_dl, sockaddr_in, sockaddr_in6, strlen, AF_INET, AF_INET6, AF_LINK,
    IFF_BROADCAST,
};

use crate::target::getifaddrs;
use crate::utils::{ipv4_from_in_addr, ipv6_from_in6_addr, make_ipv4_netmask, make_ipv6_netmask};
use crate::{Error, NetworkInterface, NetworkInterfaceConfig, Result};

impl NetworkInterfaceConfig for NetworkInterface {
    fn show() -> Result<Vec<NetworkInterface>> {
        let mut network_interfaces: HashMap<String, NetworkInterface> = HashMap::new();

        for netifa in getifaddrs()? {
            let netifa_addr = netifa.ifa_addr;
            if netifa_addr.is_null() {
                continue;
            }
            let netifa_family = unsafe { (*netifa_addr).sa_family as i32 };

            let mut network_interface = match netifa_family {
                AF_LINK => {
                    let name = make_netifa_name(&netifa)?;
                    let mac = make_mac_addrs(&netifa);
                    let index = netifa_index(&netifa);
                    NetworkInterface {
                        name,
                        mac_addr: mac,
                        addr: Vec::new(),
                        index,
                    }
                }
                AF_INET => {
                    let socket_addr = netifa_addr as *const sockaddr_in;
                    let internet_address = unsafe { (*socket_addr).sin_addr };
                    let name = make_netifa_name(&netifa)?;
                    let index = netifa_index(&netifa);
                    let netmask = make_ipv4_netmask(&netifa);
                    let addr = ipv4_from_in_addr(&internet_address)?;
                    let broadcast = make_ipv4_broadcast_addr(&netifa)?;
                    NetworkInterface::new_afinet(name.as_str(), addr, netmask, broadcast, index)
                }
                AF_INET6 => {
                    let socket_addr = netifa_addr as *const sockaddr_in6;
                    let internet_address = unsafe { (*socket_addr).sin6_addr };
                    let name = make_netifa_name(&netifa)?;
                    let index = netifa_index(&netifa);
                    let netmask = make_ipv6_netmask(&netifa);
                    let addr = ipv6_from_in6_addr(&internet_address)?;
                    let broadcast = make_ipv6_broadcast_addr(&netifa)?;
                    NetworkInterface::new_afinet6(name.as_str(), addr, netmask, broadcast, index)
                }
                _ => continue,
            };

            network_interfaces
                .entry(network_interface.name.clone())
                .and_modify(|old| {
                    old.addr.append(&mut network_interface.addr);
                    if old.mac_addr.is_none() && network_interface.mac_addr.is_some() {
                        old.mac_addr = network_interface.mac_addr.take();
                    }
                })
                .or_insert(network_interface);
        }

        Ok(network_interfaces.into_values().collect())
    }
}

fn make_netifa_name(netifa: &libc::ifaddrs) -> Result<String> {
    let data = netifa.ifa_name as *const u8;
    let len = unsafe { strlen(data as *const libc::c_char) };
    let bytes_slice = unsafe { from_raw_parts(data, len) };
    String::from_utf8(bytes_slice.to_vec()).map_err(Error::from)
}

fn make_ipv4_broadcast_addr(netifa: &libc::ifaddrs) -> Result<Option<Ipv4Addr>> {
    let ifa_dstaddr = netifa.ifa_dstaddr;
    if ifa_dstaddr.is_null() || (netifa.ifa_flags & IFF_BROADCAST as libc::c_uint) == 0 {
        return Ok(None);
    }
    if unsafe { (*ifa_dstaddr).sa_family as i32 } != AF_INET {
        return Ok(None);
    }
    let socket_addr = ifa_dstaddr as *const sockaddr_in;
    let internet_address = unsafe { (*socket_addr).sin_addr };
    let addr = ipv4_from_in_addr(&internet_address)?;
    Ok(Some(addr))
}

fn make_ipv6_broadcast_addr(netifa: &libc::ifaddrs) -> Result<Option<Ipv6Addr>> {
    let ifa_dstaddr = netifa.ifa_dstaddr;
    if ifa_dstaddr.is_null() || (netifa.ifa_flags & IFF_BROADCAST as libc::c_uint) == 0 {
        return Ok(None);
    }
    if unsafe { (*ifa_dstaddr).sa_family as i32 } != AF_INET6 {
        return Ok(None);
    }
    let socket_addr = ifa_dstaddr as *const sockaddr_in6;
    let internet_address = unsafe { (*socket_addr).sin6_addr };
    if internet_address.s6_addr == [0u8; 16] {
        return Ok(None);
    }
    let addr = ipv6_from_in6_addr(&internet_address)?;
    Ok(Some(addr))
}

fn make_mac_addrs(netifa: &libc::ifaddrs) -> Option<String> {
    let sdl = unsafe { &*(netifa.ifa_addr as *const sockaddr_dl) };
    let alen = sdl.sdl_alen as usize;
    if alen == 0 {
        return None;
    }
    let nlen = sdl.sdl_nlen as usize;
    let sdl_ptr = sdl as *const sockaddr_dl as *const u8;
    let data_offset = unsafe {
        std::ptr::addr_of!(sdl.sdl_data)
            .cast::<u8>()
            .offset_from(sdl_ptr)
    } as usize;
    if (sdl.sdl_len as usize) < data_offset + nlen + alen {
        return None;
    }
    let mac_slice = unsafe { from_raw_parts(sdl_ptr.add(data_offset + nlen), alen) };
    Some(
        mac_slice
            .iter()
            .map(|x| format!("{:02x}", x))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

fn netifa_index(netifa: &libc::ifaddrs) -> u32 {
    let name = netifa.ifa_name as *const libc::c_char;
    unsafe { if_nametoindex(name) }
}
