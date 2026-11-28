pub mod app_store;
pub mod bond;
pub mod config;
pub mod container;
pub mod crowdsec;
pub mod dhcp_wol;
pub mod ebpf;
pub mod error;
pub mod firewall;
pub mod multicast;
pub mod network;
pub mod nic_tuning;
pub mod sysext;
pub mod upnp;
pub mod validation;

pub use app_store::{
    APP_CONTAINER_PREFIX, AppCatalogEntry, AppCategory, AppFieldSpec, AppFieldType,
    AppInstallRequest, InstalledApp, app_container_name, build_app_container_request,
    builtin_app_catalog,
};
pub use bond::{BondConfig, BondLacpRate, BondMode, BondXmitHashPolicy, validate_bonds};
pub use config::{
    DnsIntegrationConfig, RouterConfig, SystemConfig, WireGuardConfig, WireGuardPeer, is_valid_mac,
};
pub use container::{
    ContainerActionResult, ContainerConfig, ContainerCreateRequest, ContainerImagePullRequest,
    ContainerImageSummary, ContainerLogLine, ContainerMountSpec, ContainerNetworkCreateRequest,
    ContainerNetworkSummary, ContainerPortBinding, ContainerRuntimeInfo, ContainerRuntimeKind,
    ContainerSummary, ContainerVolumeSummary,
};
pub use crowdsec::{CrowdSecConfig, CrowdSecDecision, CrowdSecStatus};
pub use dhcp_wol::{
    CustomHostEntry, DhcpCustomOption, WolRequest, WolResult, validate_custom_hosts,
    validate_dhcp_custom_options, validate_wol_mac,
};
pub use ebpf::{DomainPolicyRule, EbpfConfig, EbpfRuntimeStatus, EbpfTrafficStat};
pub use error::{ModelError, Result};
pub use firewall::{
    FirewallAction, FirewallConfig, FirewallRule, FirewallZone, Ipv6NatMode, PortForwardRule,
    TransportProto, parse_ipv6_mask_expr,
};
pub use multicast::{IptvConfig, MdnsConfig};
pub use network::{
    AcmeChallengeType, AcmeConfig, CakeDiffserv, ConntrackEntry, ConntrackKillRequest, DdnsConfig,
    DdnsIpVersion, DdnsProvider, DdnsRuntimeStatus, DhcpLeaseEntry, DhcpStaticLease,
    DiskHealthReport, HardwareAlert, HardwareHealthSnapshot, HealthSeverity, HostInterfaceSnapshot,
    InterfacePin, InterfaceRole, Ipv6LanMode, Ipv6PdSlice, LanConfig, MultiWanConfig, MultiWanMode,
    MultiWanRuntimeStatus, PolicyRuleConfig, ProbeProtocol, QdiscAlgo, QosConfig,
    QosInterfaceConfig, StaticRouteConfig, ThermalSensorReading, TlsRuntimeStatus, VlanConfig,
    WanConfig, WanHealthState, WanProbeResult, WanProto, WanRuntimeState, wan_fwmark, wan_table_id,
};
pub use nic_tuning::{
    EffectiveNicTuning, NicCapabilitiesSnapshot, NicOffloadCapabilities, NicTuningConfig,
    NicTuningProfile, OffloadFeatureState, RpsMode, is_valid_cpu_mask, validate_nic_tuning,
};
pub use sysext::{
    SysextActionResult, SysextImageStatus, SysextRuntimeStatus, sanitize_sysext_filename,
};
pub use upnp::{UpnpConfig, UpnpLeaseEntry};
pub use validation::{
    validate_endpoint, validate_host_or_ip, validate_hostname, validate_http_url,
    validate_identifier, validate_ifname, validate_ifname_pattern, validate_ip_net, validate_label,
    validate_no_control_chars, validate_socket_addr_str, validate_wg_key_b64,
};
