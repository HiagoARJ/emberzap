/**
 * Lista do modo "nova conversa": contatos da agenda (de `listContacts`, já na store) filtrados pela
 * busca e, se o texto for um número, a opção de abrir `<número>@s.whatsapp.net` direto.
 *
 * Com `newChatFor === "document"` (botão "Enviar documento" da tela vazia), escolher a conversa
 * abre o seletor de arquivo e manda como documento.
 */
import { useVirtualizer } from "@tanstack/react-virtual";
import { forwardRef, memo, useDeferredValue, useEffect, useImperativeHandle, useMemo, useRef, useState } from "react";
import { Avatar } from "@/components/Avatar";
import { IconUser } from "@/icons";
import { cn } from "@/lib/cn";
import { jidFromTypedNumber, normalizeText, phoneFromJid, queryMatcher } from "@/lib/format";
import { api } from "@/lib/ipc";
import type { Contact, Jid } from "@/lib/types";
import { pickFile } from "@/settings/files";
import { useChats } from "@/stores/chats";
import { reportError } from "@/stores/notify";
import { useUi } from "@/stores/ui";
import { Empty } from "./Empty";

const ROW = 64;

export interface NewChatListHandle {
  focusFirst: () => void;
  openFirst: () => void;
}

type Item = { type: "number"; jid: Jid; label: string } | { type: "header"; label: string } | { type: "contact"; contact: Contact };

async function sendDocument(jid: Jid) {
  try {
    const path = await pickFile("Escolher documento");
    if (!path) return;
    await api.sendMedia(jid, path, "document", null);
  } catch (e) {
    reportError("send_media", e);
  }
}

export function startChat(jid: Jid) {
  const ui = useUi.getState();
  const forDoc = ui.newChatFor === "document";
  ui.setNewChat(false);
  ui.openChat(jid);
  if (forDoc) void sendDocument(jid);
}

const ContactRow = memo(function ContactRow({ contact, cursor, onPick }: { contact: Contact; cursor: boolean; onPick: (jid: Jid) => void }) {
  const phone = phoneFromJid(contact.jid);
  return (
    <div
      role="option"
      aria-selected={false}
      onClick={() => onPick(contact.jid)}
      className={cn("mx-[10px] flex h-[60px] cursor-pointer items-center gap-[14px] rounded-[10px] px-[13px] hover:bg-row-hover", cursor && "fz-cursor")}
    >
      <Avatar jid={contact.jid} name={contact.displayName} url={contact.avatarUrl} size={44} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[16px] text-fg">{contact.displayName}</div>
        {phone && phone !== contact.displayName && <div className="truncate text-[13.5px] text-muted">{phone}</div>}
      </div>
    </div>
  );
});

export const NewChatList = forwardRef<NewChatListHandle, { onEscape: () => void }>(function NewChatList({ onEscape }, ref) {
  const contacts = useChats((s) => s.contacts);
  const chats = useChats((s) => s.chats);
  // A agenda pode ter sido lida antes da sincronização: relê ao abrir.
  useEffect(() => void useChats.getState().reloadContacts(), []);
  const query = useDeferredValue(useUi((s) => s.query));
  const scrollRef = useRef<HTMLDivElement>(null);
  const [cursor, setCursor] = useState(-1);

  // Ordenados uma vez por carga de contatos (não a cada tecla). Como no WhatsApp, a lista mostra
  // só quem está salvo na agenda; o app também conhece participantes de grupo e quem mandou
  // mensagem sem estar salvo (só o número), e esses só aparecem ao buscar, em "Outras pessoas".
  const { saved, others } = useMemo(() => {
    const saved: { c: Contact; n: string }[] = [];
    const others: { c: Contact; n: string }[] = [];
    for (const c of contacts.values()) {
      if (!c.jid.endsWith("@s.whatsapp.net")) continue;
      (c.name?.trim() ? saved : others).push({ c, n: normalizeText(c.displayName) });
    }
    for (const ch of chats)
      if (ch.kind === "direct" && !contacts.has(ch.jid))
        others.push({ c: { jid: ch.jid, name: null, pushName: null, displayName: ch.displayName, avatarUrl: ch.avatarUrl }, n: normalizeText(ch.displayName) });
    saved.sort((a, b) => a.n.localeCompare(b.n));
    others.sort((a, b) => a.n.localeCompare(b.n));
    return { saved, others };
  }, [contacts, chats]);

  const items = useMemo<Item[]>(() => {
    const match = queryMatcher(query);
    const list: Item[] = [];
    const typed = jidFromTypedNumber(query);
    if (typed && !contacts.has(typed)) list.push({ type: "number", jid: typed, label: phoneFromJid(typed) ?? typed });
    const found = match ? saved.filter((x) => match(x.n, x.c.jid)) : saved;
    if (found.length) list.push({ type: "header", label: match ? "Contatos encontrados" : "Contatos no WhatsApp" });
    for (const x of found) list.push({ type: "contact", contact: x.c });
    if (match) {
      const rest = others.filter((x) => match(x.n, x.c.jid));
      if (rest.length) list.push({ type: "header", label: "Outras pessoas" });
      for (const x of rest) list.push({ type: "contact", contact: x.c });
    }
    return list;
  }, [saved, others, query, contacts]);

  const pickable = useMemo(() => items.map((it, i) => (it.type === "header" ? -1 : i)).filter((i) => i >= 0), [items]);

  const virt = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollRef.current,
    estimateSize: (i) => (items[i]?.type === "header" ? 44 : ROW),
    overscan: 6,
  });

  const pick = (it: Item | undefined) => {
    if (!it || it.type === "header") return;
    startChat(it.type === "number" ? it.jid : it.contact.jid);
  };

  useImperativeHandle(ref, () => ({
    focusFirst: () => {
      scrollRef.current?.focus();
      setCursor(pickable[0] ?? -1);
    },
    openFirst: () => pick(items[cursor >= 0 ? cursor : (pickable[0] ?? -1)]),
  }));

  if (!items.length) {
    return <Empty icon={IconUser} title={query.trim() ? "Nenhum contato encontrado" : "Nenhum contato ainda"} text="Digite um número com DDI e DDD (ex.: 55 11 91234-5678) para começar uma conversa." />;
  }

  const onKeyDown = (e: React.KeyboardEvent) => {
    const at = pickable.indexOf(cursor);
    const go = (n: number) => {
      e.preventDefault();
      const i = pickable[Math.max(0, Math.min(pickable.length - 1, n))];
      if (i === undefined) return;
      setCursor(i);
      virt.scrollToIndex(i, { align: "auto" });
    };
    if (e.key === "ArrowDown") go(at + 1);
    else if (e.key === "ArrowUp") {
      if (at <= 0) {
        e.preventDefault();
        onEscape();
      } else go(at - 1);
    } else if (e.key === "Enter") {
      e.preventDefault();
      pick(items[cursor]);
    } else if (e.key === "Escape") {
      e.preventDefault();
      onEscape();
    }
  };

  return (
    <div ref={scrollRef} role="listbox" aria-label="Contatos" tabIndex={0} onKeyDown={onKeyDown} className="fz-listbox fz-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain pb-2 outline-none">
      <div className="relative w-full" style={{ height: virt.getTotalSize() }}>
        {virt.getVirtualItems().map((v) => {
          const it = items[v.index]!;
          return (
            <div key={v.key} className="absolute top-0 left-0 flex w-full items-center" style={{ height: v.size, transform: `translateY(${v.start}px)` }}>
              {it.type === "header" ? (
                <div className="px-[23px] pt-3 text-[14px] text-accent">{it.label}</div>
              ) : it.type === "number" ? (
                <div
                  role="option"
                  aria-selected={false}
                  onClick={() => pick(it)}
                  className={cn("mx-[10px] flex h-[60px] w-full cursor-pointer items-center gap-[14px] rounded-[10px] px-[13px] hover:bg-row-hover", v.index === cursor && "fz-cursor")}
                >
                  <span className="flex h-11 w-11 shrink-0 items-center justify-center rounded-full bg-fab text-on-fab">
                    <IconUser size={22} />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[16px] text-fg">Conversar com {it.label}</div>
                    <div className="truncate text-[13.5px] text-muted">Número fora da sua lista de contatos</div>
                  </div>
                </div>
              ) : (
                <div className="w-full">
                  <ContactRow contact={it.contact} cursor={v.index === cursor} onPick={startChat} />
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
});
