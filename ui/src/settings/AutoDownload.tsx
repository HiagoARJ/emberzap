/**
 * Download automático de mídia: a página "Armazenamento e dados" das configurações e o mesmo
 * conjunto de interruptores por conversa (painel "Dados da conversa").
 *
 *   <StoragePage />                       // Configurações › Armazenamento e dados
 *   <ChatAutoDownload jid={jid} />        // Padrão (seguir configurações) | Personalizado
 */
import { useCallback, useEffect, useId, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/Button";
import { Segmented, Switch } from "@/components/controls";
import { IconFolder, IconInfo, IconReset, IconSparkles } from "@/icons";
import { RULE_KINDS, SIZE_LIMITS, normalizeRules, rulesFor } from "@/chat/autoDownload";
import { api } from "@/lib/ipc";
import { DEFAULT_AUTO_DOWNLOAD, type AutoDownloadRules, type Jid, type MediaFolder, type MediaKind, type MediaStorage, type TidyResult } from "@/lib/types";
import { cn } from "@/lib/cn";
import { reportError } from "@/stores/notify";
import { useSettings } from "@/stores/settings";
import { Divider, Group, Note, ToggleRow } from "./parts";

type RuleKey = Exclude<keyof AutoDownloadRules, "maxSizeMb">;

const sizeLabel = (mb: number) => SIZE_LIMITS.find((o) => o.value === mb)?.label ?? `${mb} MB`;

/** Resumo de uma regra: "Fotos, Áudios, Figurinhas · até 16 MB". */
export function rulesSummary(r: AutoDownloadRules): string {
  const on = RULE_KINDS.filter((k) => r[k.kind as RuleKey]).map((k) => k.label);
  if (!on.length) return "Nada";
  const list = on.length === RULE_KINDS.length ? "Tudo" : on.join(", ");
  return `${list} · ${r.maxSizeMb > 0 ? `até ${sizeLabel(r.maxSizeMb)}` : "sem limite de tamanho"}`;
}

/** Interruptores por tipo + limite de tamanho. `compact` = no painel da conversa (sem recuo). */
export function RulesEditor({ rules, onChange, disabled, compact }: { rules: AutoDownloadRules; onChange: (r: AutoDownloadRules) => void; disabled?: boolean; compact?: boolean }) {
  const base = useId();
  const pad = compact ? "px-0" : "px-6";
  return (
    <div className={cn(disabled && "pointer-events-none opacity-50")} aria-disabled={disabled}>
      {RULE_KINDS.map(({ kind, label }) => {
        const id = `${base}-${kind}`;
        return (
          <div key={kind} className={cn("flex items-center gap-4 py-2.5", pad)}>
            <label htmlFor={id} className="min-w-0 flex-1 cursor-pointer text-[15px] text-fg">
              {label}
            </label>
            <Switch id={id} label={label} checked={rules[kind as RuleKey]} disabled={disabled} onChange={(v) => onChange({ ...rules, [kind as MediaKind]: v })} />
          </div>
        );
      })}
      <div className={cn("pt-3 pb-2", pad)}>
        <div className="text-[15px] text-fg">Tamanho máximo por arquivo</div>
        <div className="mt-0.5 mb-2.5 text-[13px] leading-snug text-muted">Arquivos maiores só baixam quando você pedir.</div>
        <Segmented<string>
          label="Tamanho máximo por arquivo"
          value={String(rules.maxSizeMb)}
          onChange={(v) => onChange({ ...rules, maxSizeMb: Number(v) })}
          options={SIZE_LIMITS.map((o) => ({ value: String(o.value), label: o.label }))}
        />
      </div>
    </div>
  );
}

const FOLDER_LABELS: Record<MediaFolder, string> = {
  stickers: "Figurinhas",
  chats: "Conversas",
  groups: "Grupos",
  community: "Canais e comunidades",
  status: "Status",
  "status-saved": "Status salvos",
  links: "Prévias de link",
  other: "Soltos (versão antiga)",
};

/** Prazo da mídia de canais e comunidades, em minutos (0 = sem prazo). */
export const COMMUNITY_TTL_OPTIONS = [
  { value: 30, label: "30 min" },
  { value: 60, label: "1 h" },
  { value: 360, label: "6 h" },
  { value: 1440, label: "24 h" },
  { value: 0, label: "Nunca" },
];

export function formatBytes(bytes: number): string {
  if (bytes < 1024 * 1024) return `${Math.max(0, Math.round(bytes / 1024))} KB`;
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(bytes < 10 * 1024 * 1024 ? 1 : 0).replace(".", ",")} MB`;
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(1).replace(".", ",")} GB`;
}

/** "785 arquivos organizados, 158 repetidos juntados, 293 apagados (420 MB)". */
export function tidySummary(r: TidyResult): string {
  const parts: string[] = [];
  if (r.moved) parts.push(`${r.moved} ${r.moved === 1 ? "arquivo organizado" : "arquivos organizados"}`);
  if (r.deduplicated) parts.push(`${r.deduplicated} ${r.deduplicated === 1 ? "repetido juntado" : "repetidos juntados"}`);
  if (r.filesRemoved) parts.push(`${r.filesRemoved} ${r.filesRemoved === 1 ? "apagado" : "apagados"} (${formatBytes(r.bytesRemoved)})`);
  if (r.statusesRemoved) parts.push(`${r.statusesRemoved} ${r.statusesRemoved === 1 ? "status expirado" : "status expirados"}`);
  return parts.length ? parts.join(", ") : "Já estava tudo em ordem.";
}

/** Uso de cada pasta, prazo da mídia de comunidades e "Organizar e limpar agora". */
function MediaFolders() {
  const ttl = useSettings((x) => x.settings.communityMediaTtlMinutes);
  const update = useSettings((x) => x.update);
  const [usage, setUsage] = useState<MediaStorage | null>(null);
  const [busy, setBusy] = useState(false);
  const load = useCallback(() => api.mediaStorage().then(setUsage, (e) => reportError("media_storage", e)), []);
  useEffect(() => {
    void load();
  }, [load]);
  const tidy = async () => {
    setBusy(true);
    try {
      const result = await api.tidyMedia();
      toast.success("Mídia organizada", { description: tidySummary(result) });
      await load();
    } catch (e) {
      reportError("tidy_media", e);
    } finally {
      setBusy(false);
    }
  };
  const rows = usage?.folders.filter((f) => f.files > 0 || f.folder !== "other") ?? [];
  const total = rows.reduce((n, f) => n + f.bytes, 0);
  return (
    <Group title="Pastas de mídia">
      <div className="px-6 pb-1 text-[13px] leading-snug text-muted">
        Cada conta tem a própria pasta, separada em figurinhas, conversas, grupos (uma pasta por grupo), canais e comunidades e status. Figurinhas repetidas ficam uma vez só, e a mesma foto em outra conversa não ocupa espaço de novo.
      </div>
      <div className="px-6 py-2" aria-busy={!usage}>
        {rows.map((f) => (
          <div key={f.folder} className={cn("flex items-baseline gap-3 py-1 text-[14px]", f.folder === "other" && "font-medium")}>
            <span className="min-w-0 flex-1 truncate text-fg">{FOLDER_LABELS[f.folder]}</span>
            <span className="shrink-0 text-[12.5px] text-muted">
              {f.files} {f.files === 1 ? "arquivo" : "arquivos"}
            </span>
            <span className="w-20 shrink-0 text-right text-fg tabular-nums">{formatBytes(f.bytes)}</span>
          </div>
        ))}
        {usage && (
          <div className="mt-1 flex items-baseline gap-3 border-t border-divider pt-2 text-[14px] font-medium">
            <span className="flex-1 text-fg">Total</span>
            <span className="w-20 text-right text-fg tabular-nums">{formatBytes(total)}</span>
          </div>
        )}
      </div>
      <div className="px-6 pt-2 pb-2">
        <div className="text-[15px] text-fg">Mídia de canais e comunidades</div>
        <div className="mt-0.5 mb-2.5 text-[13px] leading-snug text-muted">
          Sai do computador depois desse tempo. A mensagem continua na conversa e baixa de novo se você abrir. Suas figurinhas e as favoritas ficam.
        </div>
        <Segmented<string>
          label="Prazo da mídia de canais e comunidades"
          value={String(ttl)}
          onChange={(v) => void update({ communityMediaTtlMinutes: Number(v) })}
          options={COMMUNITY_TTL_OPTIONS.map((o) => ({ value: String(o.value), label: o.label }))}
        />
      </div>
      <div className="flex flex-wrap gap-2 px-6 pt-3">
        <Button size="sm" variant="secondary" icon={IconSparkles} loading={busy} onClick={() => void tidy()}>
          Organizar e limpar agora
        </Button>
        <Button size="sm" variant="ghost" icon={IconFolder} onClick={() => api.openMediaFolder().catch((e) => reportError("open_media_folder", e))}>
          Abrir pasta de mídia
        </Button>
      </div>
      <Note icon={IconInfo}>
        Isso já acontece sozinho ao abrir o app e a cada 15 minutos. O botão serve para dados de uma versão antiga, de outra conta ou para liberar espaço na hora.
      </Note>
    </Group>
  );
}

export function StoragePage() {
  const s = useSettings((x) => x.settings);
  const update = useSettings((x) => x.update);
  const rules = normalizeRules(s.autoDownload);
  const custom = Object.keys(s.autoDownloadOverrides ?? {}).length;
  const isDefault = s.autoDownloadEnabled && JSON.stringify(rules) === JSON.stringify(DEFAULT_AUTO_DOWNLOAD);
  return (
    <div className="pb-6">
      <Group title="Download automático de mídia">
        <ToggleRow
          title="Baixar mídia automaticamente"
          description={s.autoDownloadEnabled ? "As mídias marcadas abaixo baixam sozinhas ao chegar e ao aparecer na conversa." : "Nada baixa sozinho; toque na mídia para baixar. Conversas personalizadas seguem as próprias regras."}
          checked={s.autoDownloadEnabled}
          onChange={(autoDownloadEnabled) => void update({ autoDownloadEnabled })}
        />
        <RulesEditor rules={rules} disabled={!s.autoDownloadEnabled} onChange={(autoDownload) => void update({ autoDownload })} />
        <div className="px-6 pt-2">
          <Button size="sm" variant="ghost" icon={IconReset} disabled={isDefault} onClick={() => void update({ autoDownloadEnabled: true, autoDownload: DEFAULT_AUTO_DOWNLOAD })}>
            Restaurar padrão
          </Button>
        </div>
      </Group>
      <Note icon={IconInfo}>
        {custom
          ? `${custom === 1 ? "1 conversa usa" : `${custom} conversas usam`} regras próprias (em “Dados da conversa” › Download automático de mídia), que valem mesmo com a chave geral desligada.`
          : "Cada conversa pode ter regras próprias: abra “Dados da conversa” no menu ⋮ dela."}
      </Note>
      <Divider />
      <MediaFolders />
    </div>
  );
}

/** Download automático de uma conversa: seguir o padrão ou regras próprias. */
export function ChatAutoDownload({ jid }: { jid: Jid }) {
  const s = useSettings((x) => x.settings);
  const update = useSettings((x) => x.update);
  const { rules, custom } = rulesFor(s, jid);
  const fallback = rulesFor({ ...s, autoDownloadOverrides: {} }, jid);
  const setOverride = (r: AutoDownloadRules | null) => {
    const overrides = { ...(s.autoDownloadOverrides ?? {}) };
    if (r) overrides[jid] = normalizeRules(r);
    else delete overrides[jid];
    void update({ autoDownloadOverrides: overrides });
  };
  return (
    <div>
      <Segmented<"default" | "custom">
        label="Download automático desta conversa"
        value={custom ? "custom" : "default"}
        onChange={(v) => setOverride(v === "custom" ? (custom ? rules : { ...fallback.rules }) : null)}
        options={[
          { value: "default", label: "Padrão" },
          { value: "custom", label: "Personalizado" },
        ]}
      />
      {custom ? (
        <>
          <div className="mt-2">
            <RulesEditor compact rules={rules} onChange={(r) => setOverride(r)} />
          </div>
          <Button size="sm" variant="ghost" icon={IconReset} className="mt-1 -ml-3" onClick={() => setOverride(null)}>
            Usar o padrão
          </Button>
        </>
      ) : (
        <div className="mt-2.5 text-[13.5px] leading-snug text-muted">
          Seguir configurações: {fallback.enabled ? rulesSummary(fallback.rules) : "download automático desligado"}.
        </div>
      )}
    </div>
  );
}
