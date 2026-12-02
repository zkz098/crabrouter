import { For, Show, createResource, createSignal } from "solid-js";
import { getDdnsStatus, getTlsStatus, triggerDdnsSync, triggerTlsRenew } from "../../api";
import { t } from "../../i18n";
import type { AcmeChallengeType } from "../../types/AcmeChallengeType";
import type { AcmeConfig } from "../../types/AcmeConfig";
import type { DdnsConfig } from "../../types/DdnsConfig";
import type { DdnsIpVersion } from "../../types/DdnsIpVersion";
import type { DdnsProvider } from "../../types/DdnsProvider";
import type { MdnsConfig } from "../../types/MdnsConfig";
import type { RouterConfig } from "../../types/RouterConfig";
import { GuideBanner, PageHeader, SubTabs } from "../ui/ArgonPrimitives";

interface Props {
  draft: RouterConfig;
  onChange: (next: RouterConfig) => void;
}

export function DnsSection(props: Props) {
  const [dnsTab, setDnsTab] = createSignal<"hosts" | "ddns_acme" | "mdns">("hosts");
  const [ddnsStatus, { mutate: setDdnsStatus }] = createResource(getDdnsStatus);
  const [tlsStatus, { mutate: setTlsStatus }] = createResource(getTlsStatus);

  function updateDdns(patch: Partial<DdnsConfig>) {
    const next = structuredClone(props.draft);
    next.ddns = { ...next.ddns, ...patch };
    props.onChange(next);
  }

  function updateAcme(patch: Partial<AcmeConfig>) {
    const next = structuredClone(props.draft);
    next.acme = { ...next.acme, ...patch };
    props.onChange(next);
  }

  function updateMdns(patch: Partial<MdnsConfig>) {
    const next = structuredClone(props.draft);
    next.mdns = { ...next.mdns, ...patch };
    props.onChange(next);
  }

  return (
    <>
      <PageHeader title={t("navDns")} subtitle={t("descDns")} />
      <GuideBanner
        title={t("netDnsGuideTitle")}
        description={t("netDnsGuideDesc")}
        variant="tip"
        dismissible
      />
      <SubTabs
        active={dnsTab()}
        onChange={setDnsTab}
        items={[
          { key: "hosts", label: t("netSubTabHosts"), icon: "i-ri-book-2-line" },
          { key: "ddns_acme", label: t("netSubTabDdnsAcme"), icon: "i-ri-lock-2-line" },
          { key: "mdns", label: t("netSubTabMdns"), icon: "i-ri-broadcast-line" },
        ]}
      />

      <Show when={dnsTab() === "ddns_acme"}>
        <section class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] p-4 sm:p-5 transition-colors hover:border-[#d4d4d8] dark:hover:border-[#3a3a3a]">
          <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
                {t("netDdnsAcmeTitle")}
              </h2>
              <p class="mt-0.5 text-xs text-[#666666] dark:text-[#a1a1aa]">
                {t("netDdnsAcmeDesc")}
              </p>
            </div>
            <div class="flex items-center gap-2">
              <button
                type="button"
                onClick={() => void triggerDdnsSync().then(setDdnsStatus)}
                class="rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-[#171717] hover:bg-[#383838] dark:bg-[#ededed] dark:hover:bg-[#d4d4d8] px-3 py-1.5 text-xs font-medium text-white dark:text-[#0a0a0a] cursor-pointer transition-colors"
              >
                {t("netSyncDdnsNow")}
              </button>
              <button
                type="button"
                onClick={() => void triggerTlsRenew().then(setTlsStatus)}
                class="rounded-lg border border-emerald-500/25 bg-emerald-500/10 hover:border border-emerald-500/20 bg-emerald-500/10 px-3 py-1.5 text-xs font-medium text-emerald-700 dark:text-emerald-400 cursor-pointer transition-colors"
              >
                {t("netRenewCert")}
              </button>
            </div>
          </div>

          <div class="grid gap-4 sm:grid-cols-2">
            <div class="space-y-2 rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-3">
              <div class="flex items-center justify-between">
                <span class="text-xs font-semibold text-[#171717] dark:text-[#ededed]">
                  DDNS 配置
                </span>
                <label class="flex items-center gap-2 text-xs text-[#171717] dark:text-[#ededed]">
                  <input
                    type="checkbox"
                    checked={props.draft.ddns.enabled}
                    onChange={(e) => updateDdns({ enabled: e.currentTarget.checked })}
                  />
                  启用
                </label>
              </div>
              <div class="grid gap-2 sm:grid-cols-2">
                <select
                  value={props.draft.ddns.provider}
                  onChange={(e) => updateDdns({ provider: e.currentTarget.value as DdnsProvider })}
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 text-xs"
                >
                  <option value="cloudflare">Cloudflare</option>
                  <option value="aliyun">阿里云 (AliDNS)</option>
                  <option value="dnspod">腾讯云 (DNSPod)</option>
                  <option value="huawei_cloud">华为云 (HuaweiCloud)</option>
                  <option value="dyn_dns2">DynDNS2</option>
                  <option value="webhook">Webhook</option>
                </select>
                <select
                  value={props.draft.ddns.ip_version}
                  onChange={(e) =>
                    updateDdns({ ip_version: e.currentTarget.value as DdnsIpVersion })
                  }
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 text-xs"
                >
                  <option value="ipv4">IPv4 (A 记录)</option>
                  <option value="ipv6">IPv6 (AAAA 记录)</option>
                </select>
                <input
                  type="text"
                  value={props.draft.ddns.domain}
                  placeholder={t("netDomainPlaceholder")}
                  onInput={(e) => updateDdns({ domain: e.currentTarget.value })}
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                />
                <input
                  type="text"
                  value={props.draft.ddns.username ?? ""}
                  placeholder="AccessKey ID / SecretId / 用户名"
                  onInput={(e) => updateDdns({ username: e.currentTarget.value || null })}
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                />
                <input
                  type="password"
                  value={props.draft.ddns.token ?? ""}
                  placeholder={t("netTokenPlaceholder")}
                  onInput={(e) => updateDdns({ token: e.currentTarget.value || null })}
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                />
                <input
                  type="text"
                  value={props.draft.ddns.zone_id ?? ""}
                  placeholder="Zone ID (Cloudflare/华为云) 或根域名"
                  onInput={(e) => updateDdns({ zone_id: e.currentTarget.value || null })}
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                />
              </div>
              <Show when={ddnsStatus()}>
                {(ds) => (
                  <div class="font-mono text-[11px] text-[#666666] dark:text-[#a1a1aa]">
                    {t("netLastIp")}: {ds().last_ip ?? "-"} · {t("netLastSync")}:{" "}
                    {ds().last_synced_at ?? "-"}
                    {ds().last_error ? ` · ${t("netErrorPrefix")}: ${ds().last_error}` : ""}
                  </div>
                )}
              </Show>
            </div>

            <div class="space-y-2 rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-3">
              <div class="flex items-center justify-between">
                <span class="text-xs font-semibold text-[#171717] dark:text-[#ededed]">
                  ACME 动态 TLS
                </span>
                <label class="flex items-center gap-2 text-xs text-[#171717] dark:text-[#ededed]">
                  <input
                    type="checkbox"
                    checked={props.draft.acme.enabled}
                    onChange={(e) => updateAcme({ enabled: e.currentTarget.checked })}
                  />
                  启用
                </label>
              </div>
              <div class="grid gap-2 sm:grid-cols-2">
                <input
                  type="text"
                  value={props.draft.acme.domain}
                  placeholder={t("netCertDomainPlaceholder")}
                  onInput={(e) => updateAcme({ domain: e.currentTarget.value })}
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                />
                <input
                  type="email"
                  value={props.draft.acme.email}
                  placeholder={t("netCertEmailPlaceholder")}
                  onInput={(e) => updateAcme({ email: e.currentTarget.value })}
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                />
                <select
                  value={props.draft.acme.challenge_type}
                  onChange={(e) =>
                    updateAcme({ challenge_type: e.currentTarget.value as AcmeChallengeType })
                  }
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 text-xs"
                >
                  <option value="http01">HTTP-01 (Standalone)</option>
                  <option value="dns_cloudflare">DNS-01 (Cloudflare)</option>
                  <option value="dns_aliyun">DNS-01 (阿里云)</option>
                  <option value="dns_dnspod">DNS-01 (腾讯云 DNSPod)</option>
                  <option value="dns_huawei_cloud">DNS-01 (华为云)</option>
                </select>
                <input
                  type="number"
                  min="1"
                  value={props.draft.acme.renew_before_days}
                  onInput={(e) =>
                    updateAcme({
                      renew_before_days: Math.max(1, Number(e.currentTarget.value) || 30),
                    })
                  }
                  class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                />
              </div>
              <Show when={tlsStatus()}>
                {(ts) => (
                  <div class="font-mono text-[11px] text-[#666666] dark:text-[#a1a1aa]">
                    {t("netCertPath")}: {ts().cert_path ?? t("netCertSelfSigned")} ·{" "}
                    {t("netCertExpires")}: {ts().expires_at ?? "-"}
                    {ts().last_error ? ` · ${t("netErrorPrefix")}: ${ts().last_error}` : ""}
                  </div>
                )}
              </Show>
            </div>
          </div>
        </section>
      </Show>

      <Show when={dnsTab() === "mdns"}>
        <section class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] p-4 sm:p-5 space-y-4">
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
                跨 VLAN 组播发现 (mDNS / Bonjour)
              </h2>
              <p class="mt-0.5 text-xs text-[#666666] dark:text-[#a1a1aa]">
                通过 Avahi 反射器跨网段转发 AirPlay、Chromecast 与局域网打印机发现报文 (UDP 5353)
              </p>
            </div>
            <label class="flex items-center gap-2 text-xs text-[#171717] dark:text-[#ededed]">
              <input
                type="checkbox"
                checked={props.draft.mdns.enabled}
                onChange={(e) => updateMdns({ enabled: e.currentTarget.checked })}
              />
              启用 mDNS 反射
            </label>
          </div>

          <Show when={props.draft.mdns.enabled}>
            <div class="grid gap-3 sm:grid-cols-3 text-xs">
              <label class="block sm:col-span-2">
                <span class="text-[#666666] dark:text-[#a1a1aa]">
                  参与反射的接口 (逗号分隔，留空自动包含全部 LAN 网桥与 LAN VLAN)
                </span>
                <input
                  type="text"
                  placeholder="br-lan, eth1.20"
                  value={props.draft.mdns.interfaces.join(", ")}
                  onInput={(e) =>
                    updateMdns({
                      interfaces: e.currentTarget.value
                        .split(",")
                        .map((s) => s.trim())
                        .filter(Boolean),
                    })
                  }
                  class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] px-2.5 py-1.5 font-mono text-xs text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed]"
                />
              </label>
              <div class="flex flex-col justify-end gap-2">
                <label class="flex items-center gap-2 text-xs text-[#171717] dark:text-[#ededed]">
                  <input
                    type="checkbox"
                    checked={props.draft.mdns.publish_workstation}
                    onChange={(e) => updateMdns({ publish_workstation: e.currentTarget.checked })}
                  />
                  广播路由器主机名 (.local)
                </label>
                <label class="flex items-center gap-2 text-xs text-[#171717] dark:text-[#ededed]">
                  <input
                    type="checkbox"
                    checked={props.draft.mdns.allow_point_to_point}
                    onChange={(e) => updateMdns({ allow_point_to_point: e.currentTarget.checked })}
                  />
                  允许点对点接口反射
                </label>
              </div>
            </div>
          </Show>
        </section>
      </Show>

      <Show when={dnsTab() === "hosts"}>
        <section class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] p-4 sm:p-5 transition-colors hover:border-[#d4d4d8] dark:hover:border-[#3a3a3a]">
          <div class="grid gap-6 lg:grid-cols-2">
            <div>
              <div class="mb-3 flex items-center justify-between gap-2">
                <div>
                  <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
                    自定义 DHCP Options (主 LAN)
                  </h2>
                  <p class="mt-0.5 text-xs text-[#666666] dark:text-[#a1a1aa]">
                    下发 NTP (42)、TFTP (66) 或自定义 dnsmasq dhcp-option。
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    const next = structuredClone(props.draft);
                    if (next.lans[0]) {
                      next.lans[0].custom_options.push({ option: "42", value: "192.168.10.1" });
                      props.onChange(next);
                    }
                  }}
                  class="rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#111111] hover:bg-[#f4f4f5] dark:hover:bg-[#1a1a1a] px-2.5 py-1 text-xs font-medium text-[#171717] dark:text-[#ededed] cursor-pointer"
                >
                  + 添加 Option
                </button>
              </div>
              <div class="space-y-2">
                <For each={props.draft.lans[0]?.custom_options ?? []}>
                  {(opt, optIdx) => (
                    <div class="grid grid-cols-5 items-center gap-2 rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-2 text-xs">
                      <input
                        type="text"
                        value={opt.option}
                        placeholder="42 或 option:ntp-server"
                        onInput={(e) => {
                          const next = structuredClone(props.draft);
                          next.lans[0].custom_options[optIdx()].option = e.currentTarget.value;
                          props.onChange(next);
                        }}
                        class="col-span-2 rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] px-2 py-1 font-mono text-xs text-[#171717] dark:text-[#ededed]"
                      />
                      <input
                        type="text"
                        value={opt.value}
                        placeholder="值 (如 192.168.10.1)"
                        onInput={(e) => {
                          const next = structuredClone(props.draft);
                          next.lans[0].custom_options[optIdx()].value = e.currentTarget.value;
                          props.onChange(next);
                        }}
                        class="col-span-2 rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] px-2 py-1 font-mono text-xs text-[#171717] dark:text-[#ededed]"
                      />
                      <button
                        type="button"
                        onClick={() => {
                          const next = structuredClone(props.draft);
                          next.lans[0].custom_options.splice(optIdx(), 1);
                          props.onChange(next);
                        }}
                        class="text-right text-xs text-rose-600 dark:text-rose-400 bg-transparent border-0 cursor-pointer"
                      >
                        删除
                      </button>
                    </div>
                  )}
                </For>
              </div>
            </div>

            <div>
              <div class="mb-3 flex items-center justify-between gap-2">
                <div>
                  <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
                    自定义静态 DNS Hosts
                  </h2>
                  <p class="mt-0.5 text-xs text-[#666666] dark:text-[#a1a1aa]">
                    映射内网域名到指定 IPv4/IPv6（自动同步 crabdns 与 dnsmasq）。
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => {
                    const next = structuredClone(props.draft);
                    next.dns.custom_hosts.push({
                      hostname: `host${next.dns.custom_hosts.length + 1}.lan`,
                      ip: "192.168.10.10",
                    });
                    props.onChange(next);
                  }}
                  class="rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#111111] hover:bg-[#f4f4f5] dark:hover:bg-[#1a1a1a] px-2.5 py-1 text-xs font-medium text-[#171717] dark:text-[#ededed] cursor-pointer"
                >
                  + 添加 Host
                </button>
              </div>
              <div class="space-y-2">
                <For each={props.draft.dns.custom_hosts}>
                  {(host, hostIdx) => (
                    <div class="grid grid-cols-5 items-center gap-2 rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-2 text-xs">
                      <input
                        type="text"
                        value={host.hostname}
                        placeholder="nas.lan"
                        onInput={(e) => {
                          const next = structuredClone(props.draft);
                          next.dns.custom_hosts[hostIdx()].hostname = e.currentTarget.value;
                          props.onChange(next);
                        }}
                        class="col-span-2 rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] px-2 py-1 font-mono text-xs text-[#171717] dark:text-[#ededed]"
                      />
                      <input
                        type="text"
                        value={host.ip}
                        placeholder="192.168.10.10"
                        onInput={(e) => {
                          const next = structuredClone(props.draft);
                          next.dns.custom_hosts[hostIdx()].ip = e.currentTarget.value;
                          props.onChange(next);
                        }}
                        class="col-span-2 rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] px-2 py-1 font-mono text-xs text-[#171717] dark:text-[#ededed]"
                      />
                      <button
                        type="button"
                        onClick={() => {
                          const next = structuredClone(props.draft);
                          next.dns.custom_hosts.splice(hostIdx(), 1);
                          props.onChange(next);
                        }}
                        class="text-right text-xs text-rose-600 dark:text-rose-400 bg-transparent border-0 cursor-pointer"
                      >
                        删除
                      </button>
                    </div>
                  )}
                </For>
              </div>
            </div>
          </div>
        </section>
      </Show>
    </>
  );
}
