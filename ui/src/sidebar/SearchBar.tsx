/**
 * Busca em pílula do painel da lista ("Pesquisar ou começar uma nova conversa"). Ctrl+F foca;
 * Esc limpa (e, vazia, sai do campo / do modo nova conversa); ↓ desce para a lista; Enter abre o 1º.
 *
 * O campo é controlado pela store, mas quem filtra usa `useDeferredValue(query)`: digitar nunca
 * espera a lista de 3000 conversas.
 */
import type { Ref } from "react";
import { IconBack, IconClose, IconSearch } from "@/icons";
import { cn } from "@/lib/cn";
import { useUi } from "@/stores/ui";

export function SearchBar({
  inputRef,
  onArrowDown,
  onEnter,
  placeholder = "Pesquisar ou começar uma nova conversa",
  onEscapeEmpty,
}: {
  inputRef: Ref<HTMLInputElement>;
  onArrowDown: () => void;
  onEnter: () => void;
  placeholder?: string;
  onEscapeEmpty?: () => void;
}) {
  const query = useUi((s) => s.query);
  const setQuery = useUi((s) => s.setQuery);
  const typing = query !== "";

  return (
    <div className="shrink-0 px-5 pt-0.5">
      <div className="group flex h-10 items-center rounded-full bg-surface pr-3 pl-4 transition-shadow focus-within:shadow-[inset_0_0_0_2px_var(--accent)]">
        {typing ? (
          <button type="button" aria-label="Limpar a busca" onClick={() => setQuery("")} className="flex h-5 w-5 shrink-0 items-center justify-center text-accent">
            <IconBack size={20} />
          </button>
        ) : (
          <IconSearch size={20} className="shrink-0 text-placeholder" />
        )}
        <input
          ref={inputRef}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder={placeholder}
          aria-label={placeholder}
          spellCheck={false}
          autoComplete="off"
          className="ml-3 h-full min-w-0 flex-1 bg-transparent text-[14.5px] text-fg outline-none placeholder:text-placeholder"
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              if (query) setQuery("");
              else if (onEscapeEmpty) onEscapeEmpty();
              else e.currentTarget.blur();
            } else if (e.key === "ArrowDown") {
              e.preventDefault();
              onArrowDown();
            } else if (e.key === "Enter") {
              e.preventDefault();
              onEnter();
            }
          }}
        />
        <button
          type="button"
          aria-label="Limpar"
          title="Limpar (Esc)"
          onClick={() => setQuery("")}
          className={cn("flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-muted hover:bg-row-hover hover:text-fg", !typing && "hidden")}
        >
          <IconClose size={17} />
        </button>
      </div>
    </div>
  );
}
