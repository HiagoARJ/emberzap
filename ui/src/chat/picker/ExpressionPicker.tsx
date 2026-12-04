// Cartão do painel de expressões: as três abas (montadas sob demanda e depois só ocultadas), o
// seletor segmentado da base, a dica compartilhada, Esc e clique fora.
import { memo, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { IconEmoji, IconGif, IconSticker, type IconComponent } from "@/icons";
import { cn } from "@/lib/cn";
import type { Jid, MessageKey } from "@/lib/types";
import { EmojiPane } from "./EmojiPane";
import { GifPane } from "./GifPane";
import { StickerPane } from "./StickerPane";
import { readTab, writeTab, type PickerTab } from "./prefs";
import { revalidate } from "./store";
import { useSharedTip } from "./tip";

export type ExpressionTab = PickerTab;

export interface ExpressionPickerProps {
  chat: Jid;
  /** "composer" mostra as três abas; "reaction"/"status" só Emoji. */
  anchor: "composer" | "reaction" | "status";
  /** Aba ao abrir; sem ela, a última usada. */
  initialTab?: ExpressionTab;
  /** Emoji escolhido (o painel não fecha; quem usa insere no cursor). */
  onEmoji(emoji: string): void;
  /** Esc, clique fora, ou depois de enviar figurinha/GIF. */
  onClose(): void;
  /** Mensagem citada ao enviar figurinha/GIF. */
  quoted?: MessageKey | null;
  /**
   * Visível? Padrão `true`. Para abrir rápido, monte uma vez e alterne só esta prop: fechado, o
   * painel continua montado (com rolagem e imagens decodificadas) e não custa nada para desenhar.
   */
  open?: boolean;
  /**
   * Elemento de referência (ex.: o botão de emoji): o cartão fica `position: fixed` logo acima
   * dele, alinhado à esquerda, dentro da janela. Sem ele, o cartão fica no fluxo onde for
   * renderizado (dentro de um popover, por exemplo). Cliques nele não contam como "fora".
   */
  anchorEl?: HTMLElement | null;
  /** Distância do `anchorEl` (px). */
  gap?: number;
  className?: string;
}

const TABS: { id: ExpressionTab; label: string; Icon: IconComponent }[] = [
  { id: "emoji", label: "Emoji", Icon: IconEmoji },
  { id: "gif", label: "GIF", Icon: IconGif },
  { id: "sticker", label: "Figurinhas", Icon: IconSticker },
];

const EmojiPaneM = memo(EmojiPane);
const GifPaneM = memo(GifPane);
const StickerPaneM = memo(StickerPane);

/** Há diálogo ou menu aberto por cima (eles tratam o próprio Esc e clique fora). */
const overlayOnTop = () => !!document.querySelector('[aria-modal="true"], [role="menu"]:not(.fz-xp-tones)');

export function ExpressionPicker({
  chat,
  anchor,
  initialTab,
  onEmoji,
  onClose,
  quoted = null,
  open = true,
  anchorEl = null,
  gap = 8,
  className,
}: ExpressionPickerProps) {
  const emojiOnly = anchor !== "composer";
  const firstTab = (): ExpressionTab => (emojiOnly ? "emoji" : (initialTab ?? readTab()));
  const [tab, setTab] = useState<ExpressionTab>(firstTab);
  const [mounted, setMounted] = useState<ReadonlySet<ExpressionTab>>(() => new Set([tab]));
  const [openSeq, setOpenSeq] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);

  // Reabriu: escolhe a aba (ajuste durante o render, sem um quadro a mais) e revalida as listas.
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      const t = firstTab();
      setTab(t);
      if (!mounted.has(t)) setMounted(new Set([...mounted, t]));
      setOpenSeq(openSeq + 1);
    }
  }
  useEffect(() => {
    if (!open || openSeq === 0) return;
    // Depois do quadro de abertura: a resposta (e a comparação das listas) não atrasa a pintura.
    const t = setTimeout(revalidate, 120);
    return () => clearTimeout(t);
  }, [open, openSeq]);

  const choose = (t: ExpressionTab) => {
    setTab(t);
    if (!mounted.has(t)) setMounted(new Set([...mounted, t]));
    writeTab(t);
  };

  const card = useRef<HTMLDivElement>(null);
  const tip = useRef<HTMLDivElement>(null);
  useSharedTip(card, tip);

  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const emojiRef = useRef(onEmoji);
  emojiRef.current = onEmoji;
  // Funções estáveis: quem usa passa setas novas a cada render, e as abas são memoizadas.
  const stableClose = useCallback(() => closeRef.current(), []);
  const stableEmoji = useCallback((e: string) => emojiRef.current(e), []);
  // Cada aba só "vê" a abertura quando está na frente: reabrir não re-renderiza as ocultas.
  const seqOf = useRef<Record<ExpressionTab, number>>({ emoji: 0, gif: 0, sticker: 0 });

  // Posição fixa acima do `anchorEl`, escrita direto no estilo (sem render extra).
  useLayoutEffect(() => {
    const el = card.current;
    if (!el || !open || !anchorEl) return;
    const place = () => {
      const r = anchorEl.getBoundingClientRect();
      const w = el.offsetWidth;
      const left = Math.max(8, Math.min(window.innerWidth - w - 8, r.left));
      el.style.left = `${Math.round(left)}px`;
      el.style.bottom = `${Math.round(window.innerHeight - r.top + gap)}px`;
    };
    place();
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [open, anchorEl, gap]);

  useEffect(() => {
    if (!open) return;
    const key = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || overlayOnTop()) return;
      e.preventDefault();
      closeRef.current();
    };
    const down = (e: PointerEvent) => {
      const t = e.target as Element | null;
      if (!t || card.current?.contains(t) || anchorEl?.contains(t)) return;
      if (overlayOnTop() || t.closest?.("[data-xp-keep], [data-sonner-toaster]")) return;
      closeRef.current();
    };
    document.addEventListener("keydown", key);
    document.addEventListener("pointerdown", down, true);
    return () => {
      document.removeEventListener("keydown", key);
      document.removeEventListener("pointerdown", down, true);
    };
  }, [open, anchorEl]);

  const active = emojiOnly ? "emoji" : tab;
  if (open) seqOf.current[active] = openSeq;
  const seq = seqOf.current;

  return (
    <div
      ref={card}
      className={cn("fz-xp", open && "fz-popover", anchorEl && "is-fixed", className)}
      data-anchor={anchor}
      data-hidden={open ? undefined : ""}
      role="dialog"
      aria-label={emojiOnly ? "Emoji" : "Emojis, GIFs e figurinhas"}
      aria-hidden={open ? undefined : true}
      inert={!open}
    >
      <div className="fz-xp-panes">
        {(mounted.has("emoji") || emojiOnly) && (
          <section className="fz-xp-pane" data-active={active === "emoji" || undefined} inert={active !== "emoji"} aria-label="Emoji">
            <EmojiPaneM onPick={stableEmoji} openSeq={seq.emoji} visible={open && active === "emoji"} />
          </section>
        )}
        {!emojiOnly && mounted.has("gif") && (
          <section className="fz-xp-pane" data-active={active === "gif" || undefined} inert={active !== "gif"} aria-label="GIF">
            <GifPaneM chat={chat} quoted={quoted} onClose={stableClose} openSeq={seq.gif} visible={open && active === "gif"} />
          </section>
        )}
        {!emojiOnly && mounted.has("sticker") && (
          <section className="fz-xp-pane" data-active={active === "sticker" || undefined} inert={active !== "sticker"} aria-label="Figurinhas">
            <StickerPaneM chat={chat} quoted={quoted} onClose={stableClose} openSeq={seq.sticker} visible={open && active === "sticker"} />
          </section>
        )}
      </div>
      {!emojiOnly && (
        <div className="fz-xp-seg" role="tablist" aria-label="Emojis, GIFs, figurinhas">
          {TABS.map(({ id, label, Icon }) => (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={tab === id}
              aria-label={label}
              data-tip=""
              className={cn("fz-xp-seg-btn", tab === id && "is-active")}
              onClick={() => choose(id)}
            >
              <Icon size={20} />
            </button>
          ))}
        </div>
      )}
      <div ref={tip} className="fz-xp-tip" role="tooltip" aria-hidden />
    </div>
  );
}
