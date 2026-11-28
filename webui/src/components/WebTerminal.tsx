import { FitAddon } from "@xterm/addon-fit";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { createSignal, onCleanup, onMount } from "solid-js";
import { openTerminalWebSocket, requestTerminalTicket } from "../api";
import { t } from "../i18n";

const SECTION_CLS =
  "rounded-xl border border-[#e9ecef] dark:border-[#232a3b] bg-white dark:bg-[#131722] p-5 shadow-[0_2px_12px_rgba(0,0,0,0.03)] dark:shadow-none";
const BTN_OUTLINE =
  "rounded-lg border border-[#e9ecef] dark:border-[#232a3b] bg-white dark:bg-[#131722] px-3 py-1.5 text-xs font-medium text-[#172b4d] dark:text-[#eef1f6] hover:bg-[#f8f9fe] dark:hover:bg-[#1c2130] transition-colors cursor-pointer";

export function WebTerminal() {
  const [ptyConnected, setPtyConnected] = createSignal(false);
  const [ptyError, setPtyError] = createSignal<string | null>(null);
  let termContainerRef: HTMLDivElement | undefined;
  let termInstance: Terminal | undefined;
  let fitAddonInstance: FitAddon | undefined;
  let ptySocket: WebSocket | undefined;
  let disposed = false;

  async function connectPtySocket(term: Terminal, fitAddon: FitAddon) {
    ptySocket?.close();
    setPtyError(null);
    try {
      const { ticket } = await requestTerminalTicket();
      if (disposed) {
        return;
      }
      const ws = openTerminalWebSocket(ticket);
      ptySocket = ws;

      ws.onopen = () => {
        setPtyConnected(true);
        fitAddon.fit();
        ws.send(
          JSON.stringify({
            type: "resize",
            cols: term.cols,
            rows: term.rows,
          }),
        );
      };
      ws.onmessage = (evt) => {
        term.write(String(evt.data));
      };
      ws.onclose = () => {
        setPtyConnected(false);
      };
      ws.onerror = () => {
        setPtyConnected(false);
      };
    } catch (err) {
      setPtyConnected(false);
      const msg = err instanceof Error ? err.message : String(err);
      setPtyError(msg);
      term.writeln(`\r\n\x1b[31m[crabrouterd] ${msg}\x1b[0m`);
    }
  }

  function reconnectTerminal() {
    if (termInstance && fitAddonInstance) {
      termInstance.clear();
      void connectPtySocket(termInstance, fitAddonInstance);
    }
  }

  onMount(() => {
    if (!termContainerRef) {
      return;
    }
    const term = new Terminal({
      cursorBlink: true,
      fontFamily:
        '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace',
      fontSize: 12,
      rows: 22,
      theme: {
        background: "#0a0a0a",
        foreground: "#ededed",
        cursor: "#0070f3",
      },
    });
    const fitAddon = new FitAddon();
    term.loadAddon(fitAddon);
    term.open(termContainerRef);
    fitAddon.fit();

    termInstance = term;
    fitAddonInstance = fitAddon;

    const dataDisp = term.onData((data) => {
      if (ptySocket && ptySocket.readyState === WebSocket.OPEN) {
        ptySocket.send(JSON.stringify({ type: "input", data }));
      }
    });

    const handleResize = () => {
      fitAddon.fit();
      if (ptySocket && ptySocket.readyState === WebSocket.OPEN) {
        ptySocket.send(
          JSON.stringify({
            type: "resize",
            cols: term.cols,
            rows: term.rows,
          }),
        );
      }
    };
    window.addEventListener("resize", handleResize);
    void connectPtySocket(term, fitAddon);

    onCleanup(() => {
      disposed = true;
      window.removeEventListener("resize", handleResize);
      dataDisp.dispose();
      ptySocket?.close();
      term.dispose();
    });
  });

  return (
    <section class={SECTION_CLS}>
      <div class="mb-3.5 flex flex-wrap items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <h2 class="text-sm font-medium text-[#171717] dark:text-[#ededed]">
            {t("diagPtyTitle")}
          </h2>
          <span
            class={`rounded-full border px-2 py-0.5 text-[11px] font-medium ${
              ptyConnected()
                ? "border-emerald-500/20 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400"
                : "border-zinc-500/20 bg-zinc-500/10 text-zinc-600 dark:text-zinc-400"
            }`}
          >
            {ptyConnected() ? t("diagPtyConnected") : t("diagPtyDisconnected")}
          </span>
          {ptyError() && (
            <span class="text-[11px] text-rose-600 dark:text-rose-400">{ptyError()}</span>
          )}
        </div>
        <button type="button" onClick={reconnectTerminal} class={BTN_OUTLINE}>
          {t("diagPtyReconnect")}
        </button>
      </div>
      <div
        ref={(el) => {
          termContainerRef = el;
        }}
        class="overflow-hidden rounded-xl border border-[#eaeaea] dark:border-[#262626] bg-[#0a0a0a] p-2.5"
      />
    </section>
  );
}
