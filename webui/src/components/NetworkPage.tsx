import { Match, Switch } from "solid-js";
import type { HostInterfaceSnapshot } from "../types/HostInterfaceSnapshot";
import type { RouterConfig } from "../types/RouterConfig";
import type { WanRuntimeState } from "../types/WanRuntimeState";
import { DnsSection } from "./network/DnsSection";
import { InterfacesSection } from "./network/InterfacesSection";
import { RoutingSection } from "./network/RoutingSection";

export type NetworkSection = "interfaces" | "routing" | "dns";

interface Props {
  section: NetworkSection;
  draft: RouterConfig;
  interfaces: HostInterfaceSnapshot[];
  wanStates: WanRuntimeState[];
  onChange: (next: RouterConfig) => void;
}

export function NetworkPage(props: Props) {
  return (
    <div class="space-y-5 animate-view-enter">
      <Switch>
        <Match when={props.section === "interfaces"}>
          <InterfacesSection
            draft={props.draft}
            interfaces={props.interfaces}
            wanStates={props.wanStates}
            onChange={props.onChange}
          />
        </Match>
        <Match when={props.section === "routing"}>
          <RoutingSection
            draft={props.draft}
            interfaces={props.interfaces}
            onChange={props.onChange}
          />
        </Match>
        <Match when={props.section === "dns"}>
          <DnsSection draft={props.draft} onChange={props.onChange} />
        </Match>
      </Switch>
    </div>
  );
}
