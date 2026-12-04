// Busca dentro da conversa, sobre as mensagens já carregadas (as páginas antigas entram à medida
// que se rola ou pula para elas).
import { useEffect, useMemo, useRef, useState } from "react";
import { IconChevronDown, IconChevronUp, IconClose, IconSearch } from "@/icons";
import { normalize } from "./emoji-data";
import { searchableText } from "./messages";
import { jumpTo, setSearchOpen, useChatStore } from "./store";
import { IconButton } from "@/components";

export function SearchBar() {
  const messages = useChatStore((s) => s.messages);
  const [query, setQuery] = useState("");
  const [pos, setPos] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => input.current?.focus(), []);

  /** Ids das mensagens que casam, da mais recente para a mais antiga. */
  const hits = useMemo(() => {
    const q = normalize(query);
    if (q.length < 2) return [];
    const out: string[] = [];
    for (let i = messages.length - 1; i >= 0; i--) {
      const m = messages[i]!;
      if (normalize(searchableText(m)).includes(q)) out.push(m.key.id);
    }
    return out;
  }, [messages, query]);

  useEffect(() => setPos(0), [query]);

  useEffect(() => {
    const id = hits[pos];
    if (id) void jumpTo(id);
    // Pular só quando a posição ou a busca mudam, não a cada mensagem nova.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pos, query, hits.length > 0]);

  const step = (d: number) => hits.length && setPos((p) => (p + d + hits.length) % hits.length);

  return (
    <div className="fz-search" role="search">
      <IconSearch size={18} className="shrink-0 text-muted" />
      <input
        ref={input}
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        placeholder="Buscar nas mensagens carregadas…"
        aria-label="Buscar na conversa"
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            step(e.shiftKey ? -1 : 1);
          } else if (e.key === "Escape") {
            e.preventDefault();
            e.stopPropagation();
            setSearchOpen(false);
          }
        }}
      />
      <span className="shrink-0 text-[13px] text-muted tabular-nums" aria-live="polite">
        {query.trim().length >= 2 ? (hits.length ? `${pos + 1} de ${hits.length}` : "Nada encontrado") : ""}
      </span>
      <IconButton icon={IconChevronUp} label="Mais antiga (Enter)" size={34} iconSize={18} disabled={!hits.length} onClick={() => step(1)} />
      <IconButton icon={IconChevronDown} label="Mais recente (Shift+Enter)" size={34} iconSize={18} disabled={!hits.length} onClick={() => step(-1)} />
      <IconButton icon={IconClose} label="Fechar busca (Esc)" size={34} iconSize={18} onClick={() => setSearchOpen(false)} />
    </div>
  );
}
