import { For, Show, createSignal } from "solid-js";
import { redialWan } from "../../api";
import { t } from "../../i18n";
import type { HostInterfaceSnapshot } from "../../types/HostInterfaceSnapshot";
import type { Ipv6LanMode } from "../../types/Ipv6LanMode";
import type { LanConfig } from "../../types/LanConfig";
import type { RouterConfig } from "../../types/RouterConfig";
import type { WanConfig } from "../../types/WanConfig";
import type { WanProto } from "../../types/WanProto";
import type { WanRuntimeState } from "../../types/WanRuntimeState";
import { GuideBanner, PageHeader, SubTabs } from "../ui/ArgonPrimitives";
import { allPhysicalNames } from "./shared";

interface Props {
  draft: RouterConfig;
  interfaces: HostInterfaceSnapshot[];
  wanStates: WanRuntimeState[];
  onChange: (next: RouterConfig) => void;
}

export function InterfacesSection(props: Props) {
  const [ifaceTab, setIfaceTab] = createSignal<"wan" | "lan" | "ports">("wan");
  const [draggedIface, setDraggedIface] = createSignal<string | null>(null);

  const physicalNames = () => allPhysicalNames(props.draft, props.interfaces);

  const unassignedIfaces = () =>
    physicalNames().filter(
      (n) =>
        !props.draft.lans.some((l) => l.ports.includes(n)) &&
        !props.draft.wans.some((w) => w.device === n),
    );

  function togglePortInLan(lanIdx: number, portName: string) {
    const next = structuredClone(props.draft);
    const lan = next.lans[lanIdx];
    if (!lan) {
      return;
    }
    if (lan.ports.includes(portName)) {
      lan.ports = lan.ports.filter((p) => p !== portName);
    } else {
      for (const other of next.lans) {
        other.ports = other.ports.filter((p) => p !== portName);
      }
      lan.ports.push(portName);
    }
    props.onChange(next);
  }

  function dropToLan(lanIdx: number) {
    const iface = draggedIface();
    setDraggedIface(null);
    if (!iface) {
      return;
    }
    const next = structuredClone(props.draft);
    for (const lan of next.lans) {
      lan.ports = lan.ports.filter((p) => p !== iface);
    }
    const target = next.lans[lanIdx];
    if (target && !target.ports.includes(iface)) {
      target.ports.push(iface);
    }
    props.onChange(next);
  }

  function dropToUnassigned() {
    const iface = draggedIface();
    setDraggedIface(null);
    if (!iface) {
      return;
    }
    const next = structuredClone(props.draft);
    for (const lan of next.lans) {
      lan.ports = lan.ports.filter((p) => p !== iface);
    }
    props.onChange(next);
  }

  function updateWan(idx: number, patch: Partial<WanConfig>) {
    const next = structuredClone(props.draft);
    const cur = next.wans[idx];
    if (!cur) {
      return;
    }
    next.wans[idx] = { ...cur, ...patch };
    props.onChange(next);
  }

  function addWan() {
    const next = structuredClone(props.draft);
    next.wans.push({
      name: `wan${next.wans.length + 1}`,
      device: "eth0",
      proto: "dhcp",
      static_cidr: null,
      gateway: null,
      pppoe_username: null,
      pppoe_password: null,
      mtu: 1500,
      ipv6_pd: true,
      ipv6_pd_prefix_len: 60,
      metric: 100 + next.wans.length * 10,
      weight: 1,
      table_id: null,
      health_check_enabled: true,
      probe_targets: [],
      mac_override: null,
      modem_cidr: null,
      pppoe_lcp_interval: null,
      pppoe_lcp_failure: null,
      macvlan_parent: null,
    });
    props.onChange(next);
  }

  function removeWan(idx: number) {
    const next = structuredClone(props.draft);
    next.wans.splice(idx, 1);
    props.onChange(next);
  }

  function updateLan(idx: number, patch: Partial<LanConfig>) {
    const next = structuredClone(props.draft);
    const cur = next.lans[idx];
    if (!cur) {
      return;
    }
    next.lans[idx] = { ...cur, ...patch };
    props.onChange(next);
  }

  function addPin(mac = "", name = "") {
    const next = structuredClone(props.draft);
    next.interface_pins.push({ mac, name });
    props.onChange(next);
  }

  return (
    <>
      <PageHeader title={t("navInterfaces")} subtitle={t("descInterfaces")} />
      <GuideBanner
        title={t("netIfaceGuideTitle")}
        description={t("netIfaceGuideDesc")}
        variant="info"
        dismissible
      />
      <SubTabs
        active={ifaceTab()}
        onChange={setIfaceTab}
        items={[
          {
            key: "wan",
            label: t("netSubTabWan"),
            icon: "i-ri-global-line",
            badge: props.draft.wans.length,
          },
          {
            key: "lan",
            label: t("netSubTabLan"),
            icon: "i-ri-router-line",
            badge: props.draft.lans.length,
          },
          {
            key: "ports",
            label: t("netSubTabPorts"),
            icon: "i-ri-ethernet-line",
            badge: props.interfaces.length,
          },
        ]}
      />

      <Show when={ifaceTab() === "ports"}>
        <section class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] p-4 sm:p-5 transition-colors hover:border-[#d4d4d8] dark:hover:border-[#3a3a3a]">
          <div class="mb-3">
            <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
              {t("netPortAssignerTitle")}
            </h2>
            <p class="mt-0.5 text-xs text-[#666666] dark:text-[#a1a1aa]">
              {t("netPortAssignerDesc")}
            </p>
          </div>

          <div class="grid gap-4 md:grid-cols-2">
            <div
              onDragOver={(e) => e.preventDefault()}
              onDrop={() => dropToUnassigned()}
              class="rounded-xl border border-dashed border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-3"
            >
              <div class="mb-2 text-xs font-medium text-[#666666] dark:text-[#a1a1aa]">
                {t("netUnassignedPool")}
              </div>
              <div class="flex flex-wrap gap-2">
                <For each={unassignedIfaces()}>
                  {(name) => (
                    <div
                      draggable
                      onDragStart={() => setDraggedIface(name)}
                      class="cursor-grab rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] px-3 py-1.5 font-mono text-xs text-[#171717] dark:text-[#ededed] active:cursor-grabbing"
                    >
                      {name}
                    </div>
                  )}
                </For>
                <For each={props.draft.wans}>
                  {(wan) => (
                    <div class="rounded-lg border border-[#0070f3]/30 bg-[#0070f3]/10 px-3 py-1.5 font-mono text-xs text-[#0070f3] dark:text-sky-400">
                      {wan.device} (WAN: {wan.name})
                    </div>
                  )}
                </For>
              </div>
            </div>

            <For each={props.draft.lans}>
              {(lan, lanIdx) => (
                <div
                  onDragOver={(e) => e.preventDefault()}
                  onDrop={() => dropToLan(lanIdx())}
                  class="rounded-xl border border-sky-500/25 bg-sky-500/5 p-3"
                >
                  <div class="mb-2 flex items-center justify-between text-xs">
                    <span class="font-mono font-semibold text-sky-600 dark:text-sky-400">
                      {lan.bridge} ({lan.name})
                    </span>
                    <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netDropHere")}</span>
                  </div>
                  <div class="mb-2 flex flex-wrap gap-2">
                    <For each={lan.ports}>
                      {(port) => (
                        <div
                          draggable
                          onDragStart={() => setDraggedIface(port)}
                          class="flex cursor-grab items-center gap-1.5 rounded-lg border border-sky-500/25 bg-sky-500/10 px-2.5 py-1 font-mono text-xs text-sky-700 dark:text-sky-600 dark:text-sky-400"
                        >
                          <span>{port}</span>
                          <button
                            type="button"
                            onClick={() => togglePortInLan(lanIdx(), port)}
                            class="text-sky-600 dark:text-sky-400 hover:text-[#171717] dark:hover:text-white bg-transparent border-0 cursor-pointer"
                            title={t("netRemoveFromBridge")}
                          >
                            ×
                          </button>
                        </div>
                      )}
                    </For>
                  </div>
                  <div class="flex flex-wrap gap-2 border-t border-[#eaeaea] dark:border-[#262626] pt-2">
                    <For each={physicalNames()}>
                      {(iface) => (
                        <label class="flex items-center gap-1.5 text-xs text-[#171717] dark:text-[#ededed]">
                          <input
                            type="checkbox"
                            checked={lan.ports.includes(iface)}
                            onChange={() => togglePortInLan(lanIdx(), iface)}
                          />
                          <span class="font-mono">{iface}</span>
                        </label>
                      )}
                    </For>
                  </div>
                </div>
              )}
            </For>
          </div>
        </section>

        {/* MAC Pinning */}
        <section class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] p-4 sm:p-5 transition-colors hover:border-[#d4d4d8] dark:hover:border-[#3a3a3a]">
          <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
                {t("netMacPinTitle")}
              </h2>
              <p class="text-xs text-[#666666] dark:text-[#a1a1aa]">{t("netMacPinDesc")}</p>
            </div>
            <div class="flex gap-2">
              <Show when={props.interfaces.length > 0}>
                <button
                  type="button"
                  onClick={() => {
                    const first = props.interfaces.find(
                      (i) =>
                        i.mac &&
                        !props.draft.interface_pins.some(
                          (p) => p.mac.toLowerCase() === i.mac?.toLowerCase(),
                        ),
                    );
                    if (first?.mac) {
                      addPin(first.mac, first.name);
                    } else {
                      addPin();
                    }
                  }}
                  class="rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#111111] hover:bg-[#f4f4f5] dark:hover:bg-[#1a1a1a] px-3 py-1.5 text-xs font-medium text-[#171717] dark:text-[#ededed] cursor-pointer transition-colors"
                >
                  {t("netMacPinAdd")}
                </button>
              </Show>
            </div>
          </div>
          <div class="space-y-2">
            <For each={props.draft.interface_pins}>
              {(pin, idx) => (
                <div class="grid items-center gap-2 rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-3 sm:grid-cols-3">
                  <input
                    type="text"
                    value={pin.mac}
                    placeholder="aa:bb:cc:dd:ee:ff"
                    onInput={(e) => {
                      const next = structuredClone(props.draft);
                      next.interface_pins[idx()].mac = e.currentTarget.value;
                      props.onChange(next);
                    }}
                    class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                  />
                  <input
                    type="text"
                    value={pin.name}
                    placeholder={t("netPinNamePlaceholder")}
                    onInput={(e) => {
                      const next = structuredClone(props.draft);
                      next.interface_pins[idx()].name = e.currentTarget.value;
                      props.onChange(next);
                    }}
                    class="rounded border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                  />
                  <button
                    type="button"
                    onClick={() => {
                      const next = structuredClone(props.draft);
                      next.interface_pins.splice(idx(), 1);
                      props.onChange(next);
                    }}
                    class="text-right text-xs text-rose-600 dark:text-rose-600 dark:text-rose-400 hover:text-rose-700 dark:hover:text-rose-300 bg-transparent border-0 cursor-pointer"
                  >
                    删除
                  </button>
                </div>
              )}
            </For>
          </div>
        </section>
      </Show>

      <Show when={ifaceTab() === "wan"}>
        <section class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] p-4 sm:p-5 transition-colors hover:border-[#d4d4d8] dark:hover:border-[#3a3a3a]">
          <div class="mb-3 flex items-center justify-between">
            <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
              {t("netWanTitle")}
            </h2>
            <button
              type="button"
              onClick={addWan}
              class="rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#111111] hover:bg-[#f4f4f5] dark:hover:bg-[#1a1a1a] px-3 py-1.5 text-xs font-medium text-[#171717] dark:text-[#ededed] cursor-pointer transition-colors"
            >
              {t("netAddWan")}
            </button>
          </div>

          <div class="space-y-4">
            <For each={props.draft.wans}>
              {(wan, idx) => {
                const runtime = () => props.wanStates.find((s) => s.wan_name === wan.name);
                return (
                  <div class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-4">
                    <div class="mb-3 flex flex-wrap items-center justify-between gap-2">
                      <div class="flex items-center gap-2">
                        <span class="font-mono text-sm font-semibold text-[#0070f3] dark:text-sky-400">
                          {wan.name}
                        </span>
                        <Show when={runtime()}>
                          {(st) => (
                            <span class="rounded border border-emerald-500/20 bg-emerald-500/10 px-2 py-0.5 text-[11px] text-emerald-700 dark:text-emerald-400">
                              {st().state} · {st().ip ?? t("netNoIp")}
                            </span>
                          )}
                        </Show>
                      </div>
                      <button
                        type="button"
                        onClick={() => removeWan(idx())}
                        class="text-xs text-rose-600 dark:text-rose-600 dark:text-rose-400 hover:text-rose-700 dark:hover:text-rose-300 bg-transparent border-0 cursor-pointer"
                      >
                        删除
                      </button>
                    </div>

                    <div class="grid gap-3 sm:grid-cols-3">
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netName")}</span>
                        <input
                          type="text"
                          value={wan.name}
                          onInput={(e) => updateWan(idx(), { name: e.currentTarget.value })}
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 text-xs"
                        />
                      </label>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netDevice")}</span>
                        <input
                          type="text"
                          value={wan.device}
                          onInput={(e) => updateWan(idx(), { device: e.currentTarget.value })}
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                        />
                      </label>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netProto")}</span>
                        <select
                          value={wan.proto}
                          onChange={(e) =>
                            updateWan(idx(), { proto: e.currentTarget.value as WanProto })
                          }
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 text-xs"
                        >
                          <option value="dhcp">DHCP</option>
                          <option value="pppoe">PPPoE</option>
                          <option value="static">Static</option>
                        </select>
                      </label>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">MTU</span>
                        <input
                          type="number"
                          value={wan.mtu}
                          onInput={(e) =>
                            updateWan(idx(), { mtu: Number(e.currentTarget.value) || 1500 })
                          }
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                        />
                      </label>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netMetric")}</span>
                        <input
                          type="number"
                          value={wan.metric}
                          onInput={(e) =>
                            updateWan(idx(), { metric: Number(e.currentTarget.value) || 100 })
                          }
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                        />
                      </label>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netWeight")}</span>
                        <input
                          type="number"
                          min="1"
                          value={wan.weight}
                          onInput={(e) =>
                            updateWan(idx(), {
                              weight: Math.max(1, Number(e.currentTarget.value) || 1),
                            })
                          }
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                        />
                      </label>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netTableId")}</span>
                        <input
                          type="number"
                          value={wan.table_id ?? ""}
                          placeholder={`${t("netTableAuto")} (${101 + idx()})`}
                          onInput={(e) => {
                            const raw = e.currentTarget.value.trim();
                            updateWan(idx(), { table_id: raw ? Number(raw) : null });
                          }}
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                        />
                      </label>
                      <div class="flex flex-wrap items-center gap-3 pt-5 text-xs text-[#171717] dark:text-[#ededed]">
                        <label class="flex items-center gap-2">
                          <input
                            type="checkbox"
                            checked={wan.health_check_enabled}
                            onChange={(e) =>
                              updateWan(idx(), { health_check_enabled: e.currentTarget.checked })
                            }
                          />
                          {t("netHealthProbe")}
                        </label>
                        <label class="flex items-center gap-2">
                          <input
                            type="checkbox"
                            checked={wan.ipv6_pd}
                            onChange={(e) => updateWan(idx(), { ipv6_pd: e.currentTarget.checked })}
                          />
                          {t("netEnableIpv6Pd")}
                        </label>
                        <Show when={wan.ipv6_pd}>
                          <select
                            value={wan.ipv6_pd_prefix_len}
                            onChange={(e) =>
                              updateWan(idx(), {
                                ipv6_pd_prefix_len: Number(e.currentTarget.value) || 60,
                              })
                            }
                            class="rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2 py-1 font-mono text-xs"
                            title="申请的 IPv6-PD 前缀长度提示"
                          >
                            <option value={56}>/56 (256 个 /64 子网)</option>
                            <option value={60}>/60 (16 个 /64 子网)</option>
                            <option value={64}>/64 (单子网)</option>
                            <option value={48}>/48 (企业级)</option>
                          </select>
                        </Show>
                      </div>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">MAC 地址克隆 (可选)</span>
                        <input
                          type="text"
                          placeholder="留空使用硬件 MAC (如 aa:bb:cc:dd:ee:ff)"
                          value={wan.mac_override ?? ""}
                          onInput={(e) => {
                            const val = e.currentTarget.value.trim();
                            updateWan(idx(), { mac_override: val === "" ? null : val });
                          }}
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                        />
                      </label>
                      <label class="block text-xs">
                        <span class="text-[#666666] dark:text-[#a1a1aa]">
                          单线多拨父接口 (macvlan, 可选)
                        </span>
                        <input
                          type="text"
                          placeholder="留空直连物理口；多拨填如 eth0"
                          value={wan.macvlan_parent ?? ""}
                          onInput={(e) => {
                            const val = e.currentTarget.value.trim();
                            updateWan(idx(), { macvlan_parent: val === "" ? null : val });
                          }}
                          class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                        />
                      </label>
                    </div>

                    <Show when={runtime()?.ipv6_pd_prefix}>
                      {(pd) => (
                        <div class="mt-3 rounded-lg border border-sky-500/25 bg-sky-500/10 p-2.5 text-xs">
                          <div class="flex flex-wrap items-center justify-between gap-2">
                            <span class="font-mono text-sky-600 dark:text-sky-400">
                              {t("netPdPrefixAcquired")}: {pd()}
                            </span>
                            <span class="font-mono text-[#666666] dark:text-[#a1a1aa]">
                              WAN IPv6: {runtime()?.ipv6_addr ?? "-"}
                            </span>
                          </div>
                          <Show when={(runtime()?.ipv6_slices.length ?? 0) > 0}>
                            <div class="mt-2 flex flex-wrap gap-1.5">
                              <For each={runtime()?.ipv6_slices}>
                                {(sl) => (
                                  <span class="rounded border border-sky-500/25 bg-sky-500/10 px-2 py-0.5 font-mono text-[11px] text-sky-700 dark:text-sky-300">
                                    {sl.interface} (#{sl.subnet_id}) → {sl.prefix_cidr}
                                  </span>
                                )}
                              </For>
                            </div>
                          </Show>
                        </div>
                      )}
                    </Show>

                    <Show when={wan.proto === "static"}>
                      <div class="mt-3 grid gap-3 sm:grid-cols-2">
                        <label class="block text-xs">
                          <span class="text-[#666666] dark:text-[#a1a1aa]">
                            {t("netStaticCidr")}
                          </span>
                          <input
                            type="text"
                            value={wan.static_cidr ?? ""}
                            onInput={(e) =>
                              updateWan(idx(), { static_cidr: e.currentTarget.value })
                            }
                            class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                          />
                        </label>
                        <label class="block text-xs">
                          <span class="text-[#666666] dark:text-[#a1a1aa]">
                            {t("setupGateway")}
                          </span>
                          <input
                            type="text"
                            value={wan.gateway ?? ""}
                            onInput={(e) =>
                              updateWan(idx(), { gateway: e.currentTarget.value || null })
                            }
                            class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                          />
                        </label>
                      </div>
                    </Show>

                    <Show when={wan.proto === "pppoe"}>
                      <div class="mt-3 space-y-3">
                        <div class="grid gap-3 sm:grid-cols-2">
                          <label class="block text-xs">
                            <span class="text-[#666666] dark:text-[#a1a1aa]">
                              {t("netPppoeUser")}
                            </span>
                            <input
                              type="text"
                              value={wan.pppoe_username ?? ""}
                              onInput={(e) =>
                                updateWan(idx(), { pppoe_username: e.currentTarget.value })
                              }
                              class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 text-xs"
                            />
                          </label>
                          <label class="block text-xs">
                            <span class="text-[#666666] dark:text-[#a1a1aa]">
                              {t("netPppoePass")}
                            </span>
                            <input
                              type="password"
                              value={wan.pppoe_password ?? ""}
                              onInput={(e) =>
                                updateWan(idx(), { pppoe_password: e.currentTarget.value })
                              }
                              class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 text-xs"
                            />
                          </label>
                        </div>
                        <div class="grid gap-3 sm:grid-cols-4 items-end">
                          <label class="block text-xs sm:col-span-2">
                            <span class="text-[#666666] dark:text-[#a1a1aa]">
                              光猫桥接管理 IP (CIDR)
                            </span>
                            <input
                              type="text"
                              placeholder="如 192.168.1.2/24"
                              value={wan.modem_cidr ?? ""}
                              onInput={(e) =>
                                updateWan(idx(), { modem_cidr: e.currentTarget.value || null })
                              }
                              class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                            />
                          </label>
                          <label class="block text-xs">
                            <span class="text-[#666666] dark:text-[#a1a1aa]">LCP 间隔 (秒)</span>
                            <input
                              type="number"
                              min={1}
                              placeholder="15"
                              value={wan.pppoe_lcp_interval ?? ""}
                              onInput={(e) => {
                                const v = Number(e.currentTarget.value);
                                updateWan(idx(), { pppoe_lcp_interval: v > 0 ? v : null });
                              }}
                              class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                            />
                          </label>
                          <div class="flex items-center gap-2">
                            <label class="block flex-1 text-xs">
                              <span class="text-[#666666] dark:text-[#a1a1aa]">LCP 超限</span>
                              <input
                                type="number"
                                min={1}
                                placeholder="3"
                                value={wan.pppoe_lcp_failure ?? ""}
                                onInput={(e) => {
                                  const v = Number(e.currentTarget.value);
                                  updateWan(idx(), { pppoe_lcp_failure: v > 0 ? v : null });
                                }}
                                class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                              />
                            </label>
                            <button
                              type="button"
                              onClick={() => void redialWan(wan.name)}
                              class="mt-4 rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#111111] hover:bg-[#f4f4f5] dark:hover:bg-[#1a1a1a] px-2.5 py-1.5 text-xs font-medium text-[#171717] dark:text-[#ededed] cursor-pointer"
                            >
                              重拨
                            </button>
                          </div>
                        </div>
                      </div>
                    </Show>
                  </div>
                );
              }}
            </For>
          </div>
        </section>
      </Show>

      <Show when={ifaceTab() === "lan"}>
        <section class="rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#0a0a0a] p-4 sm:p-5 transition-colors hover:border-[#d4d4d8] dark:hover:border-[#3a3a3a]">
          <h2 class="mb-3.5 text-sm font-medium text-[#171717] dark:text-[#ededed]">
            {t("netLanTitle")}
          </h2>
          <div class="space-y-4">
            <For each={props.draft.lans}>
              {(lan, idx) => (
                <div class="grid gap-3 rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-[#fafafa] dark:bg-[#111111] p-4 sm:grid-cols-3">
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netBridgeName")}</span>
                    <input
                      type="text"
                      value={lan.bridge}
                      onInput={(e) => updateLan(idx(), { bridge: e.currentTarget.value })}
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">LAN CIDR</span>
                    <input
                      type="text"
                      value={lan.cidr}
                      onInput={(e) => updateLan(idx(), { cidr: e.currentTarget.value })}
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netLocalDomain")}</span>
                    <input
                      type="text"
                      value={lan.domain}
                      onInput={(e) => updateLan(idx(), { domain: e.currentTarget.value })}
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netDhcpStart")}</span>
                    <input
                      type="number"
                      value={lan.dhcp_start_offset}
                      onInput={(e) =>
                        updateLan(idx(), {
                          dhcp_start_offset: Number(e.currentTarget.value) || 100,
                        })
                      }
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">{t("netDhcpLimit")}</span>
                    <input
                      type="number"
                      value={lan.dhcp_limit}
                      onInput={(e) =>
                        updateLan(idx(), { dhcp_limit: Number(e.currentTarget.value) || 150 })
                      }
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                  <label class="flex items-center gap-2 pt-5 text-xs text-[#171717] dark:text-[#ededed]">
                    <input
                      type="checkbox"
                      checked={lan.dhcp_enabled}
                      onChange={(e) => updateLan(idx(), { dhcp_enabled: e.currentTarget.checked })}
                    />
                    {t("netEnableDhcp")}
                  </label>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">IPv6 分配模式</span>
                    <select
                      value={lan.ipv6_mode}
                      onChange={(e) => {
                        const mode = e.currentTarget.value as Ipv6LanMode;
                        updateLan(idx(), {
                          ipv6_mode: mode,
                          ipv6_ra_enabled: mode === "server",
                        });
                      }}
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 text-xs"
                    >
                      <option value="server">PD 子网委派 (Server / SLAAC)</option>
                      <option value="relay">IPv6 中继模式 (NDP Proxy / Relay)</option>
                      <option value="disabled">禁用 IPv6</option>
                    </select>
                  </label>
                  <Show when={lan.ipv6_mode === "relay"}>
                    <label class="block text-xs">
                      <span class="text-[#666666] dark:text-[#a1a1aa]">中继上游 WAN</span>
                      <select
                        value={lan.ipv6_relay_wan ?? ""}
                        onChange={(e) => {
                          const val = e.currentTarget.value.trim();
                          updateLan(idx(), { ipv6_relay_wan: val === "" ? null : val });
                        }}
                        class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                      >
                        <option value="">自动 (主 WAN)</option>
                        <For each={props.draft.wans}>
                          {(w) => (
                            <option value={w.name}>
                              {w.name} ({w.device})
                            </option>
                          )}
                        </For>
                      </select>
                    </label>
                  </Show>
                  <Show when={lan.ipv6_mode === "server"}>
                    <label class="flex items-center gap-2 pt-5 text-xs text-[#171717] dark:text-[#ededed]">
                      <input
                        type="checkbox"
                        checked={lan.ipv6_ra_enabled}
                        onChange={(e) =>
                          updateLan(idx(), { ipv6_ra_enabled: e.currentTarget.checked })
                        }
                      />
                      {t("netEnableRa")}
                    </label>
                  </Show>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">
                      IPv6-PD /64 子网序号 (可选 SLA ID)
                    </span>
                    <input
                      type="number"
                      min={0}
                      max={255}
                      placeholder={t("netAutoAssign")}
                      value={lan.ipv6_subnet_id ?? ""}
                      onInput={(e) => {
                        const val = e.currentTarget.value.trim();
                        updateLan(idx(), {
                          ipv6_subnet_id: val === "" ? null : Number(val),
                        });
                      }}
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">
                      IPv6 ULA 静态前缀 (可选, 如 fd00:10::1/64)
                    </span>
                    <input
                      type="text"
                      placeholder={t("netIpv6UlaPlaceholder")}
                      value={lan.ipv6_ula_cidr ?? ""}
                      onInput={(e) =>
                        updateLan(idx(), { ipv6_ula_cidr: e.currentTarget.value.trim() || null })
                      }
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                  <label class="flex items-center gap-2 pt-5 text-xs text-[#171717] dark:text-[#ededed]">
                    <input
                      type="checkbox"
                      checked={lan.stp_enabled}
                      onChange={(e) => updateLan(idx(), { stp_enabled: e.currentTarget.checked })}
                    />
                    {t("netEnableStp")}
                  </label>
                  <label class="block text-xs">
                    <span class="text-[#666666] dark:text-[#a1a1aa]">
                      STP Forward Delay (cs, 0=默认)
                    </span>
                    <input
                      type="number"
                      min={0}
                      value={lan.forward_delay_cs}
                      onInput={(e) =>
                        updateLan(idx(), {
                          forward_delay_cs: Math.max(0, Number(e.currentTarget.value) || 0),
                        })
                      }
                      class="mt-1 w-full rounded-lg border border-[#eaeaea] dark:border-[#262626] bg-white dark:bg-[#000000] text-[#171717] dark:text-[#ededed] outline-none focus:border-[#171717] dark:focus:border-[#ededed] px-2.5 py-1.5 font-mono text-xs"
                    />
                  </label>
                </div>
              )}
            </For>
          </div>
        </section>
      </Show>
    </>
  );
}
