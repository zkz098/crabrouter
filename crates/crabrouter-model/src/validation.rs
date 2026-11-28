use std::net::{IpAddr, SocketAddr};

use ipnet::IpNet;

use crate::error::{ModelError, Result};

/// Validates a Linux network interface name (`1..=15` ASCII chars, no leading `-`, no `/` or `..`).
pub fn validate_ifname(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 15 || trimmed == "." || trimmed == ".." {
        return Err(ModelError::Validation(format!(
            "{field} invalid interface name '{raw}'"
        )));
    }
    let mut chars = trimmed.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !first_ok || !rest_ok {
        return Err(ModelError::Validation(format!(
            "{field} invalid interface name '{raw}'"
        )));
    }
    Ok(())
}

/// Validates a Linux interface name or wildcard suffix pattern (e.g. `podman*`, `br-*`).
pub fn validate_ifname_pattern(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 15 || trimmed == "." || trimmed == ".." {
        return Err(ModelError::Validation(format!(
            "{field} invalid interface pattern '{raw}'"
        )));
    }
    let core = trimmed.strip_suffix('*').unwrap_or(trimmed);
    if core.is_empty() {
        return Err(ModelError::Validation(format!(
            "{field} invalid interface pattern '{raw}'"
        )));
    }
    let mut chars = core.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !first_ok || !rest_ok {
        return Err(ModelError::Validation(format!(
            "{field} invalid interface pattern '{raw}'"
        )));
    }
    Ok(())
}

/// Validates a safe config/file identifier (`1..=64` ASCII `[a-zA-Z0-9._-]`, no leading `-` or `..`).
pub fn validate_identifier(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains("..")
        || trimmed.starts_with('-')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(ModelError::Validation(format!(
            "{field} invalid identifier '{raw}'"
        )));
    }
    Ok(())
}

/// Validates a display/comment label (`1..=64` chars, no control chars or quote/brace/backslash/semicolon).
pub fn validate_label(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || trimmed
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\\' | ';' | '{' | '}'))
    {
        return Err(ModelError::Validation(format!(
            "{field} contains forbidden characters or invalid length in '{raw}'"
        )));
    }
    Ok(())
}

/// Validates an RFC 1123 hostname (`1..=253` chars, dot-separated alphanumeric/hyphen labels).
pub fn validate_hostname(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim().trim_end_matches('.');
    if trimmed.is_empty() || trimmed.len() > 253 {
        return Err(ModelError::Validation(format!(
            "{field} invalid hostname '{raw}'"
        )));
    }
    for label in trimmed.split('.') {
        if label.is_empty()
            || label.len() > 63
            || label.starts_with('-')
            || label.ends_with('-')
            || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err(ModelError::Validation(format!(
                "{field} invalid hostname '{raw}'"
            )));
        }
    }
    Ok(())
}

/// Rejects ASCII/Unicode control characters (including `\r`, `\n`, `\0`).
pub fn validate_no_control_chars(raw: &str, field: &str) -> Result<()> {
    if raw.chars().any(char::is_control) {
        return Err(ModelError::Validation(format!(
            "{field} cannot contain control or newline characters"
        )));
    }
    Ok(())
}

/// Validates a base64-encoded 32-byte `WireGuard` key (44 chars ending with `=`).
pub fn validate_wg_key_b64(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.len() != 44
        || !trimmed.ends_with('=')
        || !trimmed[..43]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/'))
    {
        return Err(ModelError::Validation(format!(
            "{field} must be a valid 32-byte base64 WireGuard key"
        )));
    }
    Ok(())
}

/// Validates an HTTP(S) URL with no whitespace, control chars, or leading `-`.
pub fn validate_http_url(raw: &str, field: &str, https_only: bool) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(ModelError::Validation(format!(
            "{field} invalid URL '{raw}'"
        )));
    }
    let rest = if let Some(after) = trimmed.strip_prefix("https://") {
        after
    } else if !https_only && let Some(after) = trimmed.strip_prefix("http://") {
        after
    } else {
        let expected = if https_only {
            "https://"
        } else {
            "http:// or https://"
        };
        return Err(ModelError::Validation(format!(
            "{field} URL must start with {expected}"
        )));
    };
    let host_port = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host_port.is_empty() {
        return Err(ModelError::Validation(format!(
            "{field} URL missing host in '{raw}'"
        )));
    }
    Ok(())
}

/// Validates a `host:port` endpoint string (e.g. `WireGuard` peer endpoint).
pub fn validate_endpoint(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('-')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(ModelError::Validation(format!(
            "{field} invalid endpoint '{raw}'"
        )));
    }
    if trimmed.parse::<SocketAddr>().is_ok() {
        return Ok(());
    }
    let Some((host, port_str)) = trimmed.rsplit_once(':') else {
        return Err(ModelError::Validation(format!(
            "{field} endpoint '{raw}' must be in host:port format"
        )));
    };
    let port: u16 = port_str.parse().map_err(|_| {
        ModelError::Validation(format!("{field} endpoint '{raw}' has invalid port"))
    })?;
    if port == 0 {
        return Err(ModelError::Validation(format!(
            "{field} endpoint '{raw}' port must be >= 1"
        )));
    }
    validate_hostname(host, field)
}

/// Validates a `SocketAddr` string.
pub fn validate_socket_addr_str(raw: &str, field: &str) -> Result<()> {
    raw.trim().parse::<SocketAddr>().map_err(|e| {
        ModelError::Validation(format!("{field} invalid socket address '{raw}': {e}"))
    })?;
    Ok(())
}

/// Validates a `host` or `IpAddr` entry (used for NTP servers).
pub fn validate_host_or_ip(raw: &str, field: &str) -> Result<()> {
    let trimmed = raw.trim();
    if trimmed.parse::<IpAddr>().is_ok() {
        return Ok(());
    }
    validate_hostname(trimmed, field)
}

/// Validates an IP/CIDR string using `IpNet`.
pub fn validate_ip_net(raw: &str, field: &str) -> Result<()> {
    raw.trim()
        .parse::<IpNet>()
        .map_err(|e| ModelError::Validation(format!("{field} invalid CIDR '{raw}': {e}")))?;
    Ok(())
}

/// Validates `SystemConfig` string fields against control/injection characters.
pub fn validate_system_fields(
    hostname: &str,
    timezone: &str,
    ota_update_url: &str,
    ntp_servers: &[String],
) -> Result<()> {
    validate_hostname(hostname, "system.hostname")?;
    let tz = timezone.trim();
    if tz.is_empty() || tz.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ModelError::Validation(format!(
            "system.timezone invalid value '{timezone}'"
        )));
    }
    let ota = ota_update_url.trim();
    if !ota.is_empty() {
        validate_http_url(ota, "system.ota_update_url", false)?;
    }
    for srv in ntp_servers {
        validate_host_or_ip(srv, "system.ntp_servers")?;
    }
    Ok(())
}

/// Validates a `WireGuardPeer`'s fields against `wg-quick` INI injection.
pub fn validate_wg_peer_fields(
    name: &str,
    public_key: &str,
    allowed_ips: &[String],
    endpoint: Option<&str>,
) -> Result<()> {
    validate_label(name, "wireguard.peer.name")?;
    validate_wg_key_b64(public_key, "wireguard.peer.public_key")?;
    if allowed_ips.is_empty() {
        return Err(ModelError::Validation(format!(
            "wireguard peer '{name}' must specify at least one allowed_ips CIDR"
        )));
    }
    for cidr in allowed_ips {
        validate_ip_net(cidr, "wireguard.peer.allowed_ips")?;
    }
    if let Some(ep) = endpoint.map(str::trim).filter(|s| !s.is_empty()) {
        validate_endpoint(ep, "wireguard.peer.endpoint")?;
    }
    Ok(())
}

/// Validates `StaticRouteConfig` fields.
pub fn validate_static_route_fields(
    destination: &str,
    gateway: Option<&str>,
    device: Option<&str>,
) -> Result<()> {
    destination
        .parse::<IpNet>()
        .map_err(|e| ModelError::Validation(format!("static route invalid destination: {e}")))?;
    if let Some(gw) = gateway {
        gw.parse::<IpAddr>()
            .map_err(|e| ModelError::Validation(format!("static route invalid gateway: {e}")))?;
    }
    if gateway.is_none() && device.is_none_or(str::is_empty) {
        return Err(ModelError::Validation(format!(
            "static route '{destination}' must specify gateway or device"
        )));
    }
    if let Some(dev) = device.map(str::trim).filter(|s| !s.is_empty()) {
        validate_ifname(dev, "routes.device")?;
    }
    Ok(())
}

/// Validates `PolicyRuleConfig` fields.
pub fn validate_policy_rule_fields(
    table_id: u32,
    src: Option<&str>,
    dst: Option<&str>,
) -> Result<()> {
    if table_id == 0 {
        return Err(ModelError::Validation(
            "policy rule table_id must be > 0".to_string(),
        ));
    }
    if let Some(src) = src {
        src.parse::<IpNet>()
            .map_err(|e| ModelError::Validation(format!("policy rule invalid src prefix: {e}")))?;
    }
    if let Some(dst) = dst {
        dst.parse::<IpNet>()
            .map_err(|e| ModelError::Validation(format!("policy rule invalid dst prefix: {e}")))?;
    }
    Ok(())
}

/// Validates a `DhcpStaticLease` entry against injection and invalid MAC/IPv4.
pub fn validate_static_lease_fields(
    lan_name: &str,
    lease_name: &str,
    mac: &str,
    ip: &str,
    hostname: Option<&str>,
    valid_mac: bool,
) -> Result<()> {
    validate_label(lease_name, "lan.static_leases.name")?;
    if let Some(host) = hostname.map(str::trim).filter(|s| !s.is_empty()) {
        validate_hostname(host, "lan.static_leases.hostname")?;
    }
    if !valid_mac {
        return Err(ModelError::Validation(format!(
            "LAN '{lan_name}' static lease '{lease_name}' invalid MAC '{mac}'"
        )));
    }
    ip.parse::<std::net::Ipv4Addr>().map_err(|e| {
        ModelError::Validation(format!(
            "LAN '{lan_name}' static lease '{lease_name}' invalid IPv4 '{ip}': {e}"
        ))
    })?;
    Ok(())
}

/// Validates an optional LAN IPv6 ULA CIDR (`<= /64` for SLAAC/RA).
pub fn validate_lan_ula_cidr(lan_name: &str, ula_cidr: Option<&str>) -> Result<()> {
    let Some(ula) = ula_cidr.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let ula_net: ipnet::Ipv6Net = ula.parse().map_err(|e| {
        ModelError::Validation(format!(
            "LAN '{lan_name}' invalid ipv6_ula_cidr '{ula}': {e}"
        ))
    })?;
    if ula_net.prefix_len() > 64 {
        return Err(ModelError::Validation(format!(
            "LAN '{lan_name}' ipv6_ula_cidr '{ula}' prefix length must be <= 64 for SLAAC/RA"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_injection_inputs() {
        assert!(validate_ifname("eth0", "dev").is_ok());
        assert!(validate_ifname("eth0.100", "dev").is_ok());
        assert!(validate_ifname("br-lan", "dev").is_ok());
        assert!(validate_ifname("-h", "dev").is_err());
        assert!(validate_ifname("eth0\",RUN+=\"x", "dev").is_err());
        assert!(validate_ifname("eth0\nPostUp=id", "dev").is_err());
        assert!(validate_ifname("../etc", "dev").is_err());

        assert!(validate_ifname_pattern("podman*", "br").is_ok());
        assert!(validate_ifname_pattern("*", "br").is_err());

        assert!(validate_label("allow-https", "rule").is_ok());
        assert!(validate_label("bad\"rule", "rule").is_err());
        assert!(validate_label("bad\nrule", "rule").is_err());

        assert!(validate_hostname("gw.example.com", "host").is_ok());
        assert!(validate_hostname("bad host", "host").is_err());
        assert!(validate_hostname("bad\ndirective", "host").is_err());
    }
}
