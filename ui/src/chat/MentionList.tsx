// Lista de menções acima do campo, como no WhatsApp: aparece ao digitar "@" num grupo e filtra
// os participantes pelo que vem depois (nome salvo, nome de perfil ou número).
import { useEffect, useRef } from "react";
import { Avatar } from "@/components";
import type { Participant } from "@/lib/types";
import { phoneFromJid } from "./labels";
import { bareJid, useChatStore } from "./store";
import { cx } from "./ui";

export function MentionList({ items, active, onPick, onHover }: { items: Participant[]; active: number; onPick: (p: Participant) => void; onHover: (i: number) => void }) {
  const avatars = useChatStore((s) => s.avatars);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);
  return (
    <div ref={list} className="fz-mention-list" role="listbox" aria-label="Mencionar participante">
      {items.map((p, i) => {
        // Como no WhatsApp: quem não está nos contatos aparece como "~Nome" com o número.
        const onlyNumber = p.name.startsWith("+");
        const title = p.saved || onlyNumber ? p.name : `~${p.name}`;
        const sub = p.saved ? (p.pushName ? `~${p.pushName}` : null) : onlyNumber ? null : phoneFromJid(p.jid);
        return (
          <button
            key={p.jid}
            type="button"
            role="option"
            aria-selected={i === active}
            data-index={i}
            className={cx("fz-mention-item", i === active && "is-active")}
            // `mousedown` com preventDefault: o campo não perde o foco nem o cursor.
            onMouseDown={(e) => {
              e.preventDefault();
              onPick(p);
            }}
            onMouseEnter={() => onHover(i)}
          >
            <Avatar jid={p.jid} name={p.name} url={avatars.get(bareJid(p.jid)) ?? null} size={32} />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-[14.5px] text-fg">{title}</span>
              {sub && <span className="block truncate text-[12.5px] text-muted">{sub}</span>}
            </span>
          </button>
        );
      })}
    </div>
  );
}
