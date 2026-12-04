/**
 * Download automático de mídia: a página "Armazenamento e dados" das configurações e o mesmo
 * conjunto de interruptores por conversa (painel "Dados da conversa").
 *
 *   <StoragePage />                       // Configurações › Armazenamento e dados
 *   <ChatAutoDownload jid={jid} />        // Padrão (seguir configurações) | Personalizado
 */
import { useId } from "react";
import { Button } from "@/components/Button";
import { Segmented, Switch } from "@/components/controls";
import { IconFolder, IconInfo, IconReset } from "@/icons";
import { RULE_KINDS, SIZE_LIMITS, normalizeRules, rulesFor } from "@/chat/autoDownload";
import { api } from "@/lib/ipc";
import { DEFAULT_AUTO_DOWNLOAD, type AutoDownloadRules, type Jid, type MediaKind } from "@/lib/types";
import { cn } from "@/lib/cn";
import { reportError } from "@/stores/notify";
import { useSettings } from "@/stores/settings";
import { Divider, Group, Note, ToggleRow } from "./parts";
import { useChatStore } from "@/chat/store";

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

/** Algum arquivo já baixado nesta sessão, para "Abrir pasta de mídia" (não há comando para a pasta). */
function useKnownMediaFile(): string | null {
  return useChatStore((s) => {
    for (let i = s.messages.length - 1; i >= 0; i--) {
      const c = s.messages[i]!.content;
      if (c.type === "media" && c.media.localPath && !c.media.localPath.includes("\\Temp\\") && !s.messages[i]!.key.fromMe) return c.media.localPath;
    }
    return null;
  });
}

export function StoragePage() {
  const s = useSettings((x) => x.settings);
  const update = useSettings((x) => x.update);
  const rules = normalizeRules(s.autoDownload);
  const custom = Object.keys(s.autoDownloadOverrides ?? {}).length;
  const isDefault = s.autoDownloadEnabled && JSON.stringify(rules) === JSON.stringify(DEFAULT_AUTO_DOWNLOAD);
  const known = useKnownMediaFile();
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
      {known && (
        <>
          <Divider />
          <Group title="Arquivos">
            <div className="px-6 py-2">
              <Button size="sm" variant="secondary" icon={IconFolder} onClick={() => api.revealPath(known).catch((e) => reportError("reveal_path", e))}>
                Abrir pasta de mídia
              </Button>
            </div>
          </Group>
        </>
      )}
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
