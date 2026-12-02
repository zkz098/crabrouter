import type { HostInterfaceSnapshot } from "../../types/HostInterfaceSnapshot";
import type { RouterConfig } from "../../types/RouterConfig";
import type { WanHealthState } from "../../types/WanHealthState";

export function healthBadgeClass(h: WanHealthState): string {
  switch (h) {
    case "healthy":
      return "border border-emerald-500/20 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400";
    case "degraded":
      return "border border-amber-500/20 bg-amber-500/10 text-amber-700 dark:text-amber-400";
    case "down":
      return "border border-rose-500/20 bg-rose-500/10 text-rose-700 dark:text-rose-600 dark:text-rose-400";
    default:
      return "border border-zinc-500/20 bg-zinc-500/10 text-zinc-600 dark:text-zinc-400";
  }
}

export function allPhysicalNames(
  draft: RouterConfig,
  interfaces: HostInterfaceSnapshot[],
): string[] {
  const names = new Set<string>(interfaces.map((i) => i.name));
  for (const wan of draft.wans) {
    names.add(wan.device);
  }
  for (const lan of draft.lans) {
    for (const p of lan.ports) {
      names.add(p);
    }
  }
  return [...names].filter((n) => !draft.lans.some((l) => l.bridge === n));
}
