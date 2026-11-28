use std::fmt::Write;
use std::net::IpAddr;

use crabrouter_model::{PortForwardRule, RouterConfig, TransportProto};
use ipnet::IpNet;

use super::extensions::{
    collect_lan_interfaces, write_ipv6_nat_postrouting, write_ipv6_nat_prerouting,
    write_modem_bridge_postrouting, write_wireguard_postrouting_rules,
};
use super::{collect_wan_ifaces, format_addr_set, format_iface_set};

pub(super) fn write_prerouting_chain(out: &mut String, cfg: &RouterConfig) {
    out.push_str(
        "    chain prerouting {\n\
         \x20       type nat hook prerouting priority dstnat; policy accept;\n",
    );
    let (lan_ifaces, lan_router_ips, _) = collect_lan_v4_info(cfg);
    for rule in &cfg.firewall.port_forwards {
        if !rule.enabled {
            continue;
        }
        let Some(zone) = cfg.firewall.zones.iter().find(|z| z.name == rule.src_zone) else {
            continue;
        };
        let Ok(dest_ip) = rule.dest_ip.trim().parse::<IpAddr>() else {
            continue;
        };
        if zone.interfaces.is_empty() {
            continue;
        }
        let ifaces = format_iface_set(&zone.interfaces);
        let protos = port_forward_protos(rule.proto);
        let (ext_expr, int_suffix) = format_port_forward_ranges(rule);
        let (nfproto, dnat_target) = match dest_ip {
            IpAddr::V4(v4) => ("ipv4", format!("dnat ip to {v4}{int_suffix}")),
            IpAddr::V6(v6) => ("ipv6", format!("dnat ip6 to [{v6}]{int_suffix}")),
        };
        for proto in &protos {
            let _ = writeln!(
                out,
                "        meta nfproto {nfproto} iifname {ifaces} {proto} dport {ext_expr} {dnat_target} comment \"{}\"",
                rule.name
            );
        }
        if let IpAddr::V4(v4) = dest_ip
            && cfg.firewall.nat_loopback
            && rule.reflection
            && !lan_ifaces.is_empty()
            && !lan_router_ips.is_empty()
        {
            let lan_set = format_iface_set(&lan_ifaces);
            let router_ip_set = format_addr_set(&lan_router_ips);
            for proto in &protos {
                let _ = writeln!(
                    out,
                    "        meta nfproto ipv4 iifname {lan_set} ip daddr != {router_ip_set} fib daddr type local {proto} dport {ext_expr} dnat ip to {v4}{int_suffix} comment \"hairpin:{}\"",
                    rule.name
                );
            }
        }
    }
    write_ipv6_nat_prerouting(out, cfg);
    out.push_str("    }\n\n");
}

pub(super) fn write_postrouting_chain(out: &mut String, cfg: &RouterConfig) {
    out.push_str(
        "    chain postrouting {\n\
         \x20       type nat hook postrouting priority srcnat; policy accept;\n",
    );
    for zone in &cfg.firewall.zones {
        if zone.masquerade && !zone.interfaces.is_empty() {
            let ifaces = format_iface_set(&zone.interfaces);
            let _ = writeln!(out, "        meta nfproto ipv4 oifname {ifaces} masquerade");
        }
    }
    write_ipv6_nat_postrouting(out, cfg);
    write_modem_bridge_postrouting(out, cfg);
    write_wireguard_postrouting_rules(out, cfg, &collect_wan_ifaces(cfg));
    write_hairpin_postrouting(out, cfg);
    out.push_str("    }\n");
}

fn write_hairpin_postrouting(out: &mut String, cfg: &RouterConfig) {
    if !cfg.firewall.nat_loopback {
        return;
    }
    let (lan_ifaces, _, lan_nets) = collect_lan_v4_info(cfg);
    if lan_ifaces.is_empty() || lan_nets.is_empty() {
        return;
    }
    let lan_set = format_iface_set(&lan_ifaces);
    let net_set = format_addr_set(&lan_nets);
    for rule in &cfg.firewall.port_forwards {
        if !rule.enabled || !rule.reflection {
            continue;
        }
        let Ok(IpAddr::V4(v4)) = rule.dest_ip.trim().parse::<IpAddr>() else {
            continue;
        };
        let int_expr = format_hairpin_int_ports(rule);
        for proto in port_forward_protos(rule.proto) {
            let _ = writeln!(
                out,
                "        meta nfproto ipv4 ct status dnat oifname {lan_set} ip saddr {net_set} ip daddr {v4} {proto} dport {int_expr} masquerade comment \"hairpin:{}\"",
                rule.name
            );
        }
    }
}

fn format_port_forward_ranges(rule: &PortForwardRule) -> (String, String) {
    let ext_expr = match rule.external_port_end {
        Some(end) if end > rule.external_port => format!("{}-{end}", rule.external_port),
        _ => rule.external_port.to_string(),
    };
    let Some(ext_end) = rule.external_port_end.filter(|&e| e > rule.external_port) else {
        return (ext_expr, format!(":{}", rule.internal_port));
    };
    let int_end = match rule.internal_port_end {
        Some(end) if end >= rule.internal_port => end,
        _ => rule
            .internal_port
            .saturating_add(ext_end - rule.external_port),
    };
    if rule.external_port == rule.internal_port && ext_end == int_end {
        // Equal 1:1 port range: omit destination port so netfilter preserves the original port.
        (ext_expr, String::new())
    } else if int_end > rule.internal_port {
        (ext_expr, format!(":{}-{int_end}", rule.internal_port))
    } else {
        (ext_expr, format!(":{}", rule.internal_port))
    }
}

fn format_hairpin_int_ports(rule: &PortForwardRule) -> String {
    let int_end = match (rule.external_port_end, rule.internal_port_end) {
        (_, Some(end)) if end > rule.internal_port => Some(end),
        (Some(ext_end), None) if ext_end > rule.external_port => {
            rule.internal_port.checked_add(ext_end - rule.external_port)
        }
        _ => None,
    };
    match int_end {
        Some(end) => format!("{}-{end}", rule.internal_port),
        None => rule.internal_port.to_string(),
    }
}

fn port_forward_protos(proto: TransportProto) -> Vec<&'static str> {
    match proto {
        TransportProto::Tcp => vec!["tcp"],
        TransportProto::Udp => vec!["udp"],
        TransportProto::TcpUdp => vec!["tcp", "udp"],
        TransportProto::Icmp | TransportProto::Any => Vec::new(),
    }
}

fn collect_lan_v4_info(cfg: &RouterConfig) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut ifaces = collect_lan_interfaces(cfg);
    let mut router_ips = Vec::new();
    let mut nets = Vec::new();
    for lan in &cfg.lans {
        if !ifaces.contains(&lan.bridge) {
            ifaces.push(lan.bridge.clone());
        }
        if let Ok(IpNet::V4(v4)) = lan.cidr.parse::<IpNet>() {
            router_ips.push(v4.addr().to_string());
            nets.push(v4.trunc().to_string());
        }
    }
    for vlan in &cfg.vlans {
        if vlan.role == crabrouter_model::InterfaceRole::Lan
            && let Some(cidr) = vlan.cidr.as_deref()
            && let Ok(IpNet::V4(v4)) = cidr.parse::<IpNet>()
        {
            router_ips.push(v4.addr().to_string());
            nets.push(v4.trunc().to_string());
        }
    }
    (ifaces, router_ips, nets)
}
