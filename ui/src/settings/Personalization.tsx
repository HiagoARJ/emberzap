/**
 * Configurações › Personalização: fundo padrão das conversas (um por tema) e ícone do programa.
 */
import { useState } from "react";
import { AppIconImage } from "@/components/Logo";
import { Button } from "@/components/Button";
import { Segmented } from "@/components/controls";
import { Spinner } from "@/components/Spinner";
import { IconImagePlus, IconInfo, IconReset, IconThemeDark, IconThemeLight } from "@/icons";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import { APP_ICON_IDS, DEFAULT_CHAT_BACKGROUND, type AppIconId } from "@/lib/types";
import { reportError } from "@/stores/notify";
import { useFileUrl, useSettings } from "@/stores/settings";
import { useTheme } from "@/stores/theme";
import type { BackgroundTheme } from "@/chat/background";
import { BackgroundEditor } from "./BackgroundEditor";
import { ICON_EXTENSIONS, pickImage } from "./files";

export const APP_ICON_LABELS: Record<AppIconId, string> = {
  default: "Padrão",
  classic: "Clássico",
  graphite: "Grafite",
  light: "Claro",
  ocean: "Oceano",
  sunset: "Pôr do sol",
  mono: "Monocromático",
  custom: "Imagem própria",
};

export const VEIL_LABEL: Record<BackgroundTheme, string> = { dark: "Escurecer", light: "Clarear" };

function SubHeading({ title, description, aside }: { title: string; description?: string; aside?: React.ReactNode }) {
  return (
    <div className="mb-3 flex items-start gap-4">
      <div className="min-w-0 flex-1">
        <div className="text-[15px] text-fg">{title}</div>
        {description && <div className="mt-0.5 text-[13px] leading-snug text-muted">{description}</div>}
      </div>
      {aside && <div className="shrink-0">{aside}</div>}
    </div>
  );
}

export function ChatBackgroundSettings() {
  const resolved = useTheme((s) => s.resolved);
  const [tab, setTab] = useState<BackgroundTheme>(resolved);
  const value = useSettings((s) => (tab === "dark" ? s.settings.chatBackgroundDark : s.settings.chatBackgroundLight));
  const overrides = useSettings((s) => Object.keys(s.settings.chatBackgroundOverrides).length);
  const set = useSettings((s) => s.setChatBackground);
  const isDefault = value.kind === "default" && value.doodles && value.dim === 0;

  return (
    <div className="py-3">
      <SubHeading
        title="Fundo das conversas"
        description={
          overrides
            ? `Um para cada tema. ${overrides === 1 ? "1 conversa tem" : `${overrides} conversas têm`} papel de parede próprio (menu ⋮ da conversa).`
            : "Um para cada tema. Para uma conversa só, use “Papel de parede…” no menu ⋮ dela."
        }
        aside={
          <Segmented<BackgroundTheme>
            label="Tema do fundo"
            value={tab}
            onChange={setTab}
            options={[
              { value: "dark", label: "Escuro", icon: IconThemeDark },
              { value: "light", label: "Claro", icon: IconThemeLight },
            ]}
          />
        }
      />
      <BackgroundEditor
        key={tab}
        value={value}
        theme={tab}
        veilLabel={VEIL_LABEL[tab]}
        onChange={(bg, opts) => void set(tab, bg, opts)}
        actions={
          <Button size="sm" variant="ghost" icon={IconReset} disabled={isDefault} onClick={() => void set(tab, DEFAULT_CHAT_BACKGROUND)}>
            Restaurar padrão
          </Button>
        }
      />
    </div>
  );
}

export function AppIconSettings() {
  const current = useSettings((s) => s.settings.appIcon);
  const customPath = useSettings((s) => s.settings.customIconPath);
  const customUrl = useFileUrl(customPath);
  const update = useSettings((s) => s.update);
  const [busy, setBusy] = useState(false);

  const chooseCustom = async () => {
    setBusy(true);
    try {
      const path = await pickImage("Escolher ícone do programa", ICON_EXTENSIONS);
      if (!path) return;
      const file = await api.importAppIcon(path);
      useSettings.getState().rememberFile(file.path, file.url);
      await update({ appIcon: "custom", customIconPath: file.path });
    } catch (e) {
      reportError("app_icon", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="py-3">
      <SubHeading title="Ícone do programa" description="Aparece na barra de tarefas, no Alt+Tab, na bandeja, na barra de título e no Explorer (o Explorer pode levar alguns instantes para atualizar). As notificações ficam com o emblema do EmberZap." />
      <div role="radiogroup" aria-label="Ícone do programa" className="grid grid-cols-[repeat(auto-fill,minmax(80px,1fr))] gap-1.5">
        {APP_ICON_IDS.map((id) => (
          <IconChoice key={id} label={APP_ICON_LABELS[id]} selected={current === id} onSelect={() => void update({ appIcon: id })}>
            <AppIconImage id={id} size={44} />
          </IconChoice>
        ))}
        {customPath && customUrl && (
          <IconChoice label="Sua imagem" selected={current === "custom"} onSelect={() => void update({ appIcon: "custom" })}>
            <AppIconImage id="custom" url={customUrl} size={44} />
          </IconChoice>
        )}
        <button
          type="button"
          onClick={() => void chooseCustom()}
          disabled={busy}
          className="group flex flex-col items-center gap-1.5 rounded-xl px-1 pt-2 pb-1.5 text-muted transition-colors hover:bg-surface-hover hover:text-fg disabled:opacity-60"
        >
          <span className="flex h-11 w-11 items-center justify-center rounded-[10px] border border-dashed border-muted/50 group-hover:border-accent group-hover:text-accent">
            {busy ? <Spinner size={18} /> : <IconImagePlus size={20} />}
          </span>
          <span className="text-center text-[11.5px] leading-tight">Imagem própria…</span>
        </button>
      </div>
      <div className="mt-3 flex gap-2 text-[12.5px] leading-snug text-muted">
        <IconInfo size={15} className="mt-px shrink-0" />
        <span>Muda o ícone da janela, da barra de tarefas e da bandeja. O atalho do Menu Iniciar continua com o ícone original.</span>
      </div>
    </div>
  );
}

function IconChoice({ label, selected, onSelect, children }: { label: string; selected: boolean; onSelect: () => void; children: React.ReactNode }) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      onClick={onSelect}
      className={cn(
        "flex flex-col items-center gap-1.5 rounded-xl px-1 pt-2 pb-1.5 transition-colors",
        selected ? "bg-accent-soft text-fg" : "text-muted hover:bg-surface-hover hover:text-fg",
      )}
    >
      <span
        className={cn(
          "flex h-11 w-11 items-center justify-center rounded-[12px] transition-shadow",
          selected && "shadow-[0_0_0_2px_var(--panel),0_0_0_4px_var(--accent)]",
        )}
      >
        {children}
      </span>
      <span className="text-center text-[11.5px] leading-tight">{label}</span>
    </button>
  );
}
