pub mod cmd;
pub mod conntrack;
pub mod dhcpcd;
pub mod ebpf;
pub mod events;
pub mod hardware;
pub mod ipv6_pd;
pub mod multi_wan;
pub mod netlink;
pub mod nftables;
pub mod nic_tuning;
pub mod pins;
pub mod pppoe;
pub mod qos;
pub mod telemetry;
pub mod wol;

use thiserror::Error;

pub type Result<T> = std::result::Result<T, NetError>;

#[derive(Debug, Error)]
pub enum NetError {
    #[error("validation failed: {0}")]
    Model(#[from] crabrouter_model::ModelError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("network apply error: {0}")]
    Apply(String),
}

pub use conntrack::{
    flush_conntrack_for_wan, kill_conntrack_flow, parse_conntrack_table, read_conntrack_table,
};
pub use dhcpcd::{WanLeaseEvent, render_dhcpcd_conf, render_dhcpcd_hook_script, sync_dhcpcd_files};
pub use ebpf::EbpfEngine;
pub use events::{
    WanEventBus, WanStateObserver, spawn_network_event_engine,
    spawn_network_event_engine_with_shutdown,
};
pub use hardware::{
    collect_hardware_health, evaluate_hardware_alerts, parse_nvme_smart_log_json,
    parse_sensors_json, parse_smartctl_json,
};
pub use ipv6_pd::{
    DownstreamIpv6Target, apply_ipv6_pd_slices_netlink, resolve_downstream_ipv6_targets,
    slice_delegated_ipv6_prefix,
};
pub use multi_wan::{
    MultiWanManager, spawn_multi_wan_engine, spawn_multi_wan_engine_with_shutdown,
};
pub use netlink::{
    DryRunNetworkBackend, LinuxNetworkBackend, NetworkBackend, NetworkDiffPlan, NetworkPaths,
    apply_rtnetlink_diff_with_wans, compute_network_diff_plan, compute_network_diff_plan_with_wans,
};
pub use nftables::{
    apply_nft_with_precheck, apply_nft_with_precheck_and_multi_wan, check_nft_syntax,
    render_nftables_ruleset, render_nftables_ruleset_with_multi_wan,
    render_nftables_ruleset_with_options,
};
pub use nic_tuning::{apply_nic_tuning, probe_nic_capabilities, render_nic_tuning_script};
pub use pins::{
    discover_physical_nic_pins, render_systemd_link_files, render_udev_net_rules,
    sync_interface_pin_files,
};
pub use pppoe::{
    PppdManager, render_ppp_secrets, render_pppd_hook_script, render_pppd_peer, sync_pppd_files,
};
pub use qos::{apply_tc_qos, render_tc_qos_script};
pub use telemetry::read_host_interfaces;
pub use wol::send_wol_packet;
