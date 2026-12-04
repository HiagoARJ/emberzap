/**
 * Barra de título própria, no modelo do WhatsApp Desktop: faixa sólida de 36 px (a mesma cor do
 * trilho), ícone escolhido nas configurações + "ferrozap" à esquerda, botões da janela à direita.
 *
 * `data-tauri-drag-region="deep"`: o `drag.js` do Tauri sobe a árvore a partir do alvo e para no
 * primeiro elemento clicável, então os botões continuam recebendo o clique e o resto arrasta.
 * O duplo clique para maximizar também é do próprio `drag.js` — um `onDoubleClick` aqui
 * alternaria duas vezes.
 */
import { useEffect, useState } from "react";
import { Logo } from "@/components/Logo";
import { IconWindowClose, IconWindowMaximize, IconWindowMinimize, IconWindowRestore } from "@/icons";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import { useConnection } from "@/stores/connection";
import { useTheme } from "@/stores/theme";
import { ThemePicker } from "./ThemePicker";
import { windowApi } from "./window";

function WindowControls() {
  const maximized = useTheme((s) => s.maximized);
  const base = "fz-winbtn flex h-full w-[46px] shrink-0 items-center justify-center text-fg/90 transition-colors";
  return (
    <div className="flex h-full shrink-0 items-stretch">
      <button type="button" aria-label="Minimizar" title="Minimizar" onClick={() => void windowApi.minimize()} className={cn(base, "hover:bg-fg/8 active:bg-fg/5")}>
        <IconWindowMinimize size={16} strokeWidth={1.25} />
      </button>
      <button
        type="button"
        aria-label={maximized ? "Restaurar" : "Maximizar"}
        title={maximized ? "Restaurar" : "Maximizar"}
        onClick={() => void windowApi.toggleMaximize()}
        className={cn(base, "hover:bg-fg/8 active:bg-fg/5")}
      >
        {maximized ? <IconWindowRestore size={14} strokeWidth={1.25} /> : <IconWindowMaximize size={13} strokeWidth={1.25} />}
      </button>
      <button type="button" aria-label="Fechar" title="Fechar" onClick={() => void windowApi.close()} className={cn(base, "fz-winbtn-close")}>
        <IconWindowClose size={17} strokeWidth={1.25} />
      </button>
    </div>
  );
}

/** Com várias contas (cada uma na sua janela), o título diz de qual conta é esta. */
function useAccountLabel(): string | null {
  const account = useConnection((s) => s.account);
  const [several, setSeveral] = useState(false);
  useEffect(() => {
    let alive = true;
    void api.accountMode().then(
      (m) => alive && setSeveral(m.several),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, []);
  if (!several) return null;
  if (!account) return "Nova conta";
  return account.pushName?.trim() || `+${account.jid.split(/[@:]/)[0]}`;
}

export function TitleBar() {
  const demo = useConnection((s) => s.launch?.demo ?? false);
  const accountLabel = useAccountLabel();
  return (
    <header data-tauri-drag-region="deep" className="relative z-30 flex h-[var(--titlebar-h)] shrink-0 items-center">
      <div className="pointer-events-none flex min-w-0 items-center gap-[11px] pl-[11px]">
        <Logo size={18} />
        <span className="truncate text-[12px] leading-none text-fg">
          EmberZap
          {accountLabel && <span className="text-muted"> · {accountLabel}</span>}
        </span>
        {demo && <span className="rounded-full bg-accent-soft px-1.5 py-px text-[10px] font-medium text-accent">demonstração</span>}
      </div>
      <div className="h-full min-w-8 flex-1" />
      <ThemePicker />
      <WindowControls />
    </header>
  );
}
