// Peças pequenas da seção de ligações: ícone de "nova ligação", ícone/rótulo do tipo de ligação,
// botão de recurso indisponível (com dica) e o seletor de contato.
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { Avatar } from "@/components/Avatar";
import { TextField } from "@/components/controls";
import { Modal } from "@/components/Modal";
import { Spinner } from "@/components/Spinner";
import { Tooltip } from "@/components/Tooltip";
import { IconAdd, IconCall, IconIncomingCall, IconMissedCall, IconOutgoingCall, IconSearch, IconVideoCall, type IconComponent, type IconProps } from "@/icons";
import { cn } from "@/lib/cn";
import { matchesQuery, normalizeText, phoneFromJid } from "@/lib/format";
import type { Contact, Jid } from "@/lib/types";
import { callLabel, type CallKind } from "./logic";
import { useCallsStore } from "./store";

export const UNAVAILABLE = "Ainda não disponível no EmberZap";

/** Telefone com "+" — o catálogo não tem `IconAddCall`; composto de `IconCall` + `IconAdd`. */
export function PhonePlus({ size = 20, className }: { size?: number; className?: string }) {
  return (
    <span className={cn("relative inline-flex", className)} style={{ width: size, height: size }} aria-hidden>
      <IconCall size={size} />
      <span className="absolute -top-[3px] -right-[4px] flex rounded-full">
        <IconAdd size={Math.round(size * 0.55)} strokeWidth={2.6} />
      </span>
    </span>
  );
}

export function CallKindIcon({ kind, video, size = 16, ...rest }: { kind: CallKind; video: boolean } & IconProps) {
  const Icon: IconComponent = video ? IconVideoCall : kind === "missed" ? IconMissedCall : kind === "incoming" ? IconIncomingCall : IconOutgoingCall;
  return <Icon size={size} {...rest} />;
}

/** "📞 Ligação perdida (3)" — perdida em vermelho. */
export function CallKindLine({ kind, video, count, className }: { kind: CallKind; video: boolean; count: number; className?: string }) {
  return (
    <span className={cn("flex min-w-0 items-center gap-1.5 text-[13.5px]", kind === "missed" ? "text-danger" : "text-muted", className)}>
      <CallKindIcon kind={kind} video={video} size={15} className="shrink-0" />
      <span className="truncate">
        {callLabel(kind)}
        {count > 1 && <span className="tabular-nums"> ({count})</span>}
      </span>
    </span>
  );
}

/**
 * Botão de recurso que o backend ainda não tem: visível, com aparência desabilitada, focável (para
 * a dica aparecer também no teclado) e sem ação.
 */
export function Unavailable({ children, side = "top", className }: { children: (props: { "aria-disabled": true; onClick: (e: { preventDefault(): void }) => void; tabIndex: 0 }) => ReactNode; side?: "top" | "bottom" | "left" | "right"; className?: string }) {
  return (
    <Tooltip content={UNAVAILABLE} side={side} className={className}>
      {children({ "aria-disabled": true, onClick: (e) => e.preventDefault(), tabIndex: 0 })}
    </Tooltip>
  );
}

/** JID de usuário a partir do que foi digitado, se for um número plausível (10–15 dígitos). */
export function jidFromTyped(q: string): Jid | null {
  const d = q.replace(/\D/g, "");
  if (d.length < 10 || d.length > 15 || /[a-z]/i.test(normalizeText(q))) return null;
  return `${d}@s.whatsapp.net`;
}

export interface ContactPickerProps {
  open: boolean;
  onClose: () => void;
  title: string;
  /** Rótulo acessível da ação de cada linha ("Ligar para", "Adicionar"). */
  actionLabel: string;
  actionIcon: IconComponent;
  exclude?: readonly Jid[];
  onPick: (jid: Jid, name: string) => void;
}

export function ContactPicker({ open, onClose, title, actionLabel, actionIcon: ActionIcon, exclude, onPick }: ContactPickerProps) {
  const contacts = useCallsStore((s) => s.contacts);
  const loaded = useCallsStore((s) => s.contactsLoaded);
  const [query, setQuery] = useState("");

  useEffect(() => {
    if (!open) return;
    setQuery("");
    void useCallsStore.getState().loadContacts();
  }, [open]);

  const list = useMemo(() => {
    const skip = new Set(exclude ?? []);
    return contacts
      .filter((c) => !skip.has(c.jid) && c.jid.endsWith("@s.whatsapp.net") && matchesQuery(c.displayName, c.jid, query))
      .sort((a, b) => a.displayName.localeCompare(b.displayName, "pt-BR"));
  }, [contacts, exclude, query]);

  const typed = list.length === 0 ? jidFromTyped(query) : null;
  const pick = (c: Pick<Contact, "jid" | "displayName">) => {
    onPick(c.jid, c.displayName);
    onClose();
  };

  return (
    <Modal open={open} onClose={onClose} title={title} width={440} bodyClassName="px-0! pb-2!">
      <div className="px-5 pb-3">
        <TextField
          value={query}
          onChange={setQuery}
          onClear={() => setQuery("")}
          icon={IconSearch}
          placeholder="Pesquisar nome ou número"
          aria-label="Pesquisar contato"
          data-autofocus
          spellCheck={false}
          autoComplete="off"
          className="h-10 rounded-full! px-4"
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              const first = list[0];
              if (first) pick(first);
              else if (typed) pick({ jid: typed, displayName: phoneFromJid(typed) ?? query });
            }
          }}
        />
      </div>
      <div role="listbox" aria-label="Contatos" className="max-h-[420px] min-h-[120px] overflow-y-auto px-2">
        {!loaded ? (
          <div className="flex justify-center py-8 text-muted">
            <Spinner size={22} />
          </div>
        ) : typed ? (
          <PickerRow jid={typed} name={phoneFromJid(typed) ?? query} sub="Número digitado" onClick={() => pick({ jid: typed, displayName: phoneFromJid(typed) ?? query })} icon={ActionIcon} label={actionLabel} />
        ) : list.length === 0 ? (
          <p className="px-4 py-8 text-center text-sm text-muted">{query ? `Nenhum contato encontrado para “${query}”.` : "Nenhum contato para mostrar."}</p>
        ) : (
          list.map((c) => <PickerRow key={c.jid} jid={c.jid} name={c.displayName} url={c.avatarUrl} sub={phoneFromJid(c.jid)} onClick={() => pick(c)} icon={ActionIcon} label={actionLabel} />)
        )}
      </div>
    </Modal>
  );
}

function PickerRow({ jid, name, url, sub, onClick, icon: Icon, label }: { jid: Jid; name: string; url?: string | null; sub: string | null; onClick: () => void; icon: IconComponent; label: string }) {
  return (
    <button
      type="button"
      role="option"
      aria-selected={false}
      aria-label={`${label} ${name}`}
      onClick={onClick}
      className="group flex w-full cursor-pointer items-center gap-3 rounded-xl px-3 py-2 text-left transition-colors hover:bg-surface-hover focus-visible:bg-surface-hover"
    >
      <Avatar jid={jid} name={name} url={url} size={42} />
      <span className="flex min-w-0 flex-1 flex-col">
        <span className="truncate text-[15px] text-fg">{name}</span>
        {sub && <span className="truncate text-[12.5px] text-muted tabular-nums">{sub}</span>}
      </span>
      <span className="flex h-9 w-9 items-center justify-center rounded-full text-accent opacity-70 transition-opacity group-hover:bg-accent-soft group-hover:opacity-100">
        <Icon size={19} />
      </span>
    </button>
  );
}
