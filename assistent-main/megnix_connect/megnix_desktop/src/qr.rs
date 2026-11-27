use anyhow::{anyhow, Result};
use qrcode::QrCode;
use qrcode::render::svg;

#[cfg(target_os = "windows")]
pub fn get_local_ips() -> Vec<String> {
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH, GAA_FLAG_INCLUDE_PREFIX,
    };
    use windows::Win32::Networking::WinSock::{AF_UNSPEC, SOCKADDR_IN, AF_INET};

    let mut ips = Vec::new();
    let family = AF_UNSPEC.0 as u32;
    let flags = GAA_FLAG_INCLUDE_PREFIX;

    let mut buf_len = 15000;
    let mut buf: Vec<u8> = vec![0; buf_len as usize];

    unsafe {
        let mut ret = GetAdaptersAddresses(
            family,
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            &mut buf_len,
        );

        if ret == ERROR_BUFFER_OVERFLOW.0 {
            buf.resize(buf_len as usize, 0);
            ret = GetAdaptersAddresses(
                family,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut _),
                &mut buf_len,
            );
        }

        if ret == 0 {
            let mut curr = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
            while !curr.is_null() {
                let adapter = &*curr;
                
                // OperStatus: 1 = IfOperStatusUp
                // IfType: 24 = IF_TYPE_SOFTWARE_LOOPBACK
                if adapter.OperStatus.0 == 1 && adapter.IfType != 24 {
                    let mut addr_ptr = adapter.FirstUnicastAddress;
                    while !addr_ptr.is_null() {
                        let unicast = &*addr_ptr;
                        let sockaddr = &*unicast.Address.lpSockaddr;
                        
                        if sockaddr.sa_family == AF_INET {
                            let ipv4_addr = *(unicast.Address.lpSockaddr as *const SOCKADDR_IN);
                            let bytes = ipv4_addr.sin_addr.S_un.S_addr.to_ne_bytes();
                            let ip_str = format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]);
                            if ip_str != "127.0.0.1" && ip_str != "0.0.0.0" {
                                ips.push(ip_str);
                            }
                        }
                        addr_ptr = unicast.Next;
                    }
                }
                curr = adapter.Next;
            }
        }
    }

    if ips.is_empty() {
        ips.push("127.0.0.1".to_string());
    }

    ips
}

#[cfg(not(target_os = "windows"))]
pub fn get_local_ips() -> Vec<String> {
    vec!["127.0.0.1".to_string()]
}

/// Generates an SVG QR Code containing the specified string.
pub fn generate_qr_svg(data: &str) -> Result<String> {
    let code = QrCode::new(data.as_bytes())
        .map_err(|e| anyhow!("Failed to generate QR: {}", e))?;
    let xml = code.render::<svg::Color>()
        .min_dimensions(256, 256)
        .build();
    Ok(xml)
}

/// Generates the raw path coordinates from an SVG QR Code.
pub fn generate_qr_svg_path(data: &str) -> Result<String> {
    let svg = generate_qr_svg(data)?;
    if let Some(start) = svg.find("d=\"") {
        let path_start = start + 3;
        if let Some(end) = svg[path_start..].find('"') {
            return Ok(svg[path_start..path_start + end].to_string());
        }
    }
    Err(anyhow!("Failed to parse path from generated SVG"))
}
