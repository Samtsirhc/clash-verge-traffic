use std::{
    collections::{HashMap, HashSet},
    mem::size_of,
    net::{Ipv4Addr, Ipv6Addr},
};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL,
    },
    Networking::WinSock::{AF_INET, AF_INET6},
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
};

pub fn owners(wanted: &HashSet<(String, u16, u16)>) -> HashMap<(String, u16, u16), String> {
    let mut found = HashMap::new();
    let mut paths = HashMap::new();
    for family in [AF_INET, AF_INET6] {
        let mut size = 0;
        unsafe {
            GetExtendedTcpTable(
                std::ptr::null_mut(),
                &mut size,
                0,
                family as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
        }
        if size < 4 {
            continue;
        }
        let mut table = vec![0u8; size as usize];
        let result = unsafe {
            GetExtendedTcpTable(
                table.as_mut_ptr().cast(),
                &mut size,
                0,
                family as u32,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if result != 0 {
            continue;
        }
        let count = u32::from_ne_bytes(table[..4].try_into().unwrap_or_default()) as usize;
        for index in 0..count {
            let (ip, port, remote, pid, state) = if family == AF_INET {
                let offset = 4 + index * size_of::<MIB_TCPROW_OWNER_PID>();
                if offset + size_of::<MIB_TCPROW_OWNER_PID>() > table.len() {
                    break;
                }
                let row =
                    unsafe { std::ptr::read_unaligned(table.as_ptr().add(offset).cast::<MIB_TCPROW_OWNER_PID>()) };
                (
                    Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()).to_string(),
                    u16::from_be(row.dwLocalPort as u16),
                    u16::from_be(row.dwRemotePort as u16),
                    row.dwOwningPid,
                    row.dwState,
                )
            } else {
                let offset = 4 + index * size_of::<MIB_TCP6ROW_OWNER_PID>();
                if offset + size_of::<MIB_TCP6ROW_OWNER_PID>() > table.len() {
                    break;
                }
                let row =
                    unsafe { std::ptr::read_unaligned(table.as_ptr().add(offset).cast::<MIB_TCP6ROW_OWNER_PID>()) };
                (
                    Ipv6Addr::from(row.ucLocalAddr).to_string(),
                    u16::from_be(row.dwLocalPort as u16),
                    u16::from_be(row.dwRemotePort as u16),
                    row.dwOwningPid,
                    row.dwState,
                )
            };
            if pid == 0 || state != 5 || !wanted.contains(&(ip.clone(), port, remote)) {
                continue;
            }
            let path = paths.entry(pid).or_insert_with(|| image_path(pid));
            if !path.is_empty() {
                found.insert((ip, port, remote), path.clone());
            }
        }
    }
    found
}

fn image_path(pid: u32) -> String {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return String::new();
        }
        let mut buffer = vec![0u16; 32768];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok != 0 {
            String::from_utf16_lossy(&buffer[..len as usize])
        } else {
            String::new()
        }
    }
}
