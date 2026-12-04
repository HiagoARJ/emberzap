/**
 * Visualizador de status em tela cheia (portal sobre a janela, abaixo da barra de título).
 *
 *   <StatusViewer onOpenChat={(jid) => …} />   // monte uma vez; abre com `openStatusViewer(jid)`
 *
 * O `StatusPanel` já o monta (com os editores) — só monte aqui se passar `mountOverlays={false}`
 * ao painel. Teclado: Esc fecha; ←/→ navegam e Espaço pausa (fora do campo de resposta).
 * Clique na metade esquerda/direita do cartão navega; segurar pausa.
 *
 * Desempenho: a barra de progresso é uma animação CSS (`transform`) pausada junto com o
 * cronômetro — nada re-renderiza por quadro. A próxima imagem é pré-carregada.
 */
import { AnimatePresence, motion } from "motion/react";
import { memo, useCallback, useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { createPortal } from "react-dom";
import { toast } from "sonner";
import { Avatar } from "@/components/Avatar";
import { Menu, type MenuEntry } from "@/components/Menu";
import { ConfirmModal } from "@/components/Modal";
import { Spinner } from "@/components/Spinner";
import {
  IconBack,
  IconChats,
  IconChevronLeft,
  IconChevronRight,
  IconClose,
  IconBookmark,
  IconBookmarkFilled,
  IconDelete,
  IconDownload,
  IconEmoji,
  IconEmojiSymbols,
  IconMenu,
  IconMuted,
  IconPause,
  IconPlay,
  IconSend,
  IconStatusRead,
  IconSticker,
  IconUnmuted,
} from "@/icons";
import { RichText } from "@/chat/RichText";
import { cn } from "@/lib/cn";
import { errorMessage, isTauri } from "@/lib/ipc";
import type { Jid, StatusContact, StatusItem } from "@/lib/types";
import { section } from "./backend";
import { EmojiGrid } from "./EmojiGrid";
import { statusFont, statusTextScale } from "./fonts";
import { formatStatusTime } from "./format";
import { entryPoints, itemDurationMs, StatusTimer, stepContact, stepPosition } from "./playback";
import { closeStatusViewer, useStatusViewer } from "./store";
import "./status.css";

const QUICK_REACTIONS = ["😍", "😂", "😮"];
const HOLD_MS = 180;

export function StatusViewer({ onOpenChat }: { onOpenChat: (jid: Jid) => void }) {
  const open = useStatusViewer((s) => s.open);
  if (typeof document === "undefined") return null;
  return createPortal(<AnimatePresence>{open && <ViewerBody key="viewer" onOpenChat={onOpenChat} />}</AnimatePresence>, document.body);
}

const firstName = (name: string) => name.trim().split(/\s+/)[0] ?? name;

function isTyping(el: Element | null): boolean {
  return !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || (el as HTMLElement).isContentEditable);
}

function ViewerBody({ onOpenChat }: { onOpenChat: (jid: Jid) => void }) {
  const queue = useStatusViewer((s) => s.queue);
  const pos = useStatusViewer((s) => s.pos);
  const mine = useStatusViewer((s) => s.mine);
  const contact: StatusContact | undefined = queue[pos.c];
  const item: StatusItem | undefined = contact?.items[pos.i];
  const counts = useMemo(() => queue.map((c) => c.items.length), [queue]);

  const [manualPause, setManualPause] = useState(false);
  const [hold, setHold] = useState(false);
  const [typing, setTyping] = useState(false);
  const [menuAnchor, setMenuAnchor] = useState<HTMLElement | null>(null);
  const [emojiOpen, setEmojiOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [hidden, setHidden] = useState(() => typeof document !== "undefined" && document.hidden);
  const [readyKey, setReadyKey] = useState<string | null>(null);
  const [soundOn, setSoundOn] = useState(true);
  const [reply, setReply] = useState("");
  const [liked, setLiked] = useState<ReadonlySet<string>>(() => new Set());
  const [burst, setBurst] = useState<{ emoji: string; n: number } | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const videoRef = useRef<HTMLVideoElement>(null);

  const itemId = item?.key.id ?? "";
  const ready = readyKey === itemId;
  // Vídeo parado esperando dados: o tempo do status também espera.
  const [buffering, setBuffering] = useState(false);
  const paused = manualPause || hold || typing || !!menuAnchor || emojiOpen || confirmDelete || hidden || !ready || buffering;
  const mediaUrl = item?.content.type === "media" ? item.content.media.localUrl : null;

  const [restart, setRestart] = useState(0);
  const next = useCallback(() => {
    const s = useStatusViewer.getState();
    const p = stepPosition(
      s.queue.map((c) => c.items.length),
      s.pos,
      1,
      entryPoints(s.queue),
    );
    if (p) s.go(p);
    else closeStatusViewer();
  }, []);
  const prev = useCallback(() => {
    const s = useStatusViewer.getState();
    const p = stepPosition(
      s.queue.map((c) => c.items.length),
      s.pos,
      -1,
    );
    if (p && (p.c !== s.pos.c || p.i !== s.pos.i)) s.go(p);
    else {
      // Já no começo: recomeça o item.
      const it = s.queue[s.pos.c]?.items[s.pos.i];
      timer.current.load(it ? itemDurationMs(it) : 5000);
      setRestart((n) => n + 1);
    }
  }, []);
  const jumpContact = useCallback((dir: 1 | -1) => {
    const s = useStatusViewer.getState();
    const p = stepContact(
      s.queue.map((c) => c.items.length),
      s.pos,
      dir,
      entryPoints(s.queue),
    );
    if (p) s.go(p);
    else if (dir === 1) closeStatusViewer();
  }, []);

  const timer = useRef<StatusTimer>(null as unknown as StatusTimer);
  timer.current ??= new StatusTimer(() => nextRef.current());
  const nextRef = useRef(next);
  nextRef.current = next;
  useEffect(() => () => timer.current.dispose(), []);

  // Ordem importa: a pausa vale antes de carregar o item novo.
  useEffect(() => {
    timer.current.setPaused(paused);
  }, [paused]);
  useEffect(() => {
    if (!item) return;
    timer.current.load(itemDurationMs(item));
    setRestart((n) => n + 1);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [itemId, pos.c]);

  // Recibo de visualização.
  useEffect(() => {
    if (!item || mine || item.viewed) return;
    const key = item.key;
    useStatusViewer.getState().patchItem(key, (it) => ({ ...it, viewed: true }));
    void section()
      .api.markStatusViewed(key)
      .catch(() => undefined);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [itemId]);

  useEffect(() => setBuffering(false), [itemId]);

  // Pré-carrega o próximo: baixa a mídia se ainda não estiver no disco e aquece a imagem.
  useEffect(() => {
    const p = stepPosition(counts, pos, 1, entryPoints(queue));
    const n = p ? queue[p.c]?.items[p.i] : undefined;
    if (n?.content.type !== "media") return;
    const m = n.content.media;
    if (!m.localUrl) {
      void section()
        .api.downloadMedia(n.key)
        .catch(() => undefined);
    } else if (m.kind === "image") {
      const img = new Image();
      img.decoding = "async";
      img.src = m.localUrl;
    }
  }, [counts, pos, queue]);

  // Vídeo acompanha a pausa.
  useEffect(() => {
    const v = videoRef.current;
    if (!v) return;
    if (paused && ready) v.pause();
    else if (!paused)
      void v.play().catch(() => {
        // Autoplay com som bloqueado: continua mudo (o botão de som religa).
        if (!v.muted) {
          v.muted = true;
          setSoundOn(false);
          void v.play().catch(() => undefined);
        }
      });
    // `mediaUrl`: o <video> só aparece quando o download termina; sem isto ele ficava parado.
  }, [paused, ready, itemId, mediaUrl]);

  useEffect(() => {
    const onVis = () => setHidden(document.hidden);
    document.addEventListener("visibilitychange", onVis);
    return () => document.removeEventListener("visibilitychange", onVis);
  }, []);

  // Teclado.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || document.querySelector('[aria-modal="true"]')) return;
      if (e.key === "Escape") {
        e.preventDefault();
        if (isTyping(document.activeElement)) (document.activeElement as HTMLElement).blur();
        else closeStatusViewer();
        return;
      }
      if (isTyping(document.activeElement)) return;
      if (e.key === "ArrowRight") next();
      else if (e.key === "ArrowLeft") prev();
      else if (e.key === " ") setManualPause((v) => !v);
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [next, prev]);

  // Toque no cartão: curto navega pela metade; segurar pausa.
  const holdTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const held = useRef(false);
  const onCardDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || (e.target as Element).closest("button, input, a, video[controls], [data-no-nav]")) return;
    held.current = false;
    holdTimer.current = setTimeout(() => {
      held.current = true;
      setHold(true);
    }, HOLD_MS);
  };
  const onCardUp = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!holdTimer.current) return;
    clearTimeout(holdTimer.current);
    holdTimer.current = null;
    if (held.current) {
      held.current = false;
      setHold(false);
      return;
    }
    const r = e.currentTarget.getBoundingClientRect();
    if (e.clientX - r.left < r.width / 2) prev();
    else next();
  };
  const onCardCancel = () => {
    if (holdTimer.current) clearTimeout(holdTimer.current);
    holdTimer.current = null;
    held.current = false;
    setHold(false);
  };

  if (!contact || !item) return null;

  const isVideo = item.content.type === "media" && (item.content.media.kind === "video" || item.content.media.kind === "gif");
  const atStart = pos.c === 0 && pos.i === 0;
  const name = mine ? "Meu status" : contact.displayName;

  const sendReply = async () => {
    const text = reply.trim();
    if (!text) return;
    setReply("");
    inputRef.current?.blur();
    try {
      await section().api.replyStatus(item.key, text);
      toast.success("Resposta enviada");
    } catch (e) {
      setReply(text);
      toast.error("Não foi possível responder", { description: errorMessage(e) });
    }
  };

  const react = async (emoji: string) => {
    setBurst({ emoji: emoji || "💔", n: Date.now() });
    try {
      await section().api.reactStatus(item.key, emoji);
    } catch (e) {
      toast.error("Não foi possível reagir", { description: errorMessage(e) });
      return false;
    }
    return true;
  };

  const toggleLike = async () => {
    const id = item.key.id;
    const on = !liked.has(id);
    setLiked((s) => {
      const n = new Set(s);
      if (on) n.add(id);
      else n.delete(id);
      return n;
    });
    const ok = await react(on ? "❤️" : "");
    if (!ok)
      setLiked((s) => {
        const n = new Set(s);
        if (on) n.delete(id);
        else n.add(id);
        return n;
      });
  };

  const download = async () => {
    if (item.content.type !== "media") return;
    const m = item.content.media;
    try {
      if (!m.localPath && !m.localUrl) {
        await section().api.downloadMedia(item.key);
        toast("Baixando…");
      } else if (isTauri && m.localPath) {
        await section().api.revealPath(m.localPath);
      } else if (m.localUrl) {
        const a = document.createElement("a");
        a.href = m.localUrl;
        a.download = m.fileName ?? `status-${item.key.id}.${m.mime.split("/")[1]?.split("+")[0] ?? "bin"}`;
        a.click();
      }
    } catch (e) {
      toast.error("Não foi possível baixar", { description: errorMessage(e) });
    }
  };

  const toggleMute = async () => {
    const muted = !contact.muted;
    try {
      await section().api.muteStatus(contact.jid, muted);
      toast(muted ? `Status de ${firstName(contact.displayName)} silenciados` : `Status de ${firstName(contact.displayName)} reativados`);
      if (muted) useStatusViewer.getState().removeContact(contact.jid);
      else useStatusViewer.setState((s) => ({ queue: s.queue.map((c) => (c.jid === contact.jid ? { ...c, muted } : c)) }));
    } catch (e) {
      toast.error("Não foi possível silenciar", { description: errorMessage(e) });
    }
  };

  const toggleSave = async () => {
    const saved = !item.saved;
    try {
      await section().api.saveStatus(item.key, saved);
      useStatusViewer.getState().patchItem(item.key, (it) => ({ ...it, saved }));
      toast(saved ? "Status salvo" : "Status não fica mais salvo", {
        description: saved ? "Ele fica em “Salvos” depois das 24 horas." : "Ele some quando expirar.",
      });
    } catch (e) {
      toast.error("Não foi possível salvar", { description: errorMessage(e) });
    }
  };

  const doDelete = async () => {
    setDeleting(true);
    try {
      await section().api.deleteStatus(item.key);
      setConfirmDelete(false);
      useStatusViewer.getState().removeItem(item.key);
      toast("Status apagado");
    } catch (e) {
      toast.error("Não foi possível apagar", { description: errorMessage(e) });
    } finally {
      setDeleting(false);
    }
  };

  const menuItems: MenuEntry[] = mine
    ? [
        ...(item.content.type === "media" ? [{ label: "Baixar", icon: IconDownload, onSelect: download }] : []),
        { label: "Apagar", icon: IconDelete, danger: true, onSelect: () => setConfirmDelete(true) },
      ]
    : [
        {
          label: contact.muted ? `Reativar status de ${firstName(contact.displayName)}` : `Silenciar status de ${firstName(contact.displayName)}`,
          icon: contact.muted ? IconUnmuted : IconMuted,
          onSelect: toggleMute,
        },
        {
          label: "Ir para a conversa",
          icon: IconChats,
          onSelect: () => {
            closeStatusViewer();
            onOpenChat(contact.jid);
          },
        },
        ...(item.content.type === "media" ? [{ label: "Baixar", icon: IconDownload, onSelect: download }] : []),
      ];

  return (
    <motion.div
      className="fz-st-overlay flex flex-col select-none"
      role="dialog"
      aria-label={`Status de ${name}`}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
    >
      <div className="flex h-14 shrink-0 items-center justify-between px-3">
        <button type="button" className="fz-st-ghost h-10 w-10" aria-label="Voltar" title="Voltar" onClick={closeStatusViewer}>
          <IconBack size={22} />
        </button>
        <button type="button" className="fz-st-ghost h-10 w-10" aria-label="Fechar" title="Fechar (Esc)" onClick={closeStatusViewer}>
          <IconClose size={22} />
        </button>
      </div>

      <div className="relative flex min-h-0 flex-1 flex-col items-center">
        <div className="relative flex min-h-0 w-full flex-1 items-center justify-center gap-6">
          <button
            type="button"
            className={cn("fz-st-round h-11 w-11 shrink-0", atStart && "invisible")}
            aria-label="Anterior"
            title="Anterior (←)"
            onClick={(e) => (e.shiftKey ? jumpContact(-1) : prev())}
          >
            <IconChevronLeft size={24} />
          </button>

          <div className="fz-st-card" onPointerDown={onCardDown} onPointerUp={onCardUp} onPointerCancel={onCardCancel} onPointerLeave={onCardCancel}>
            <Content
              key={itemId}
              item={item}
              videoRef={videoRef}
              muted={!soundOn}
              onReady={() => setReadyKey(itemId)}
              onBuffering={setBuffering}
              onVideoDuration={(ms) => timer.current.setDuration(ms)}
              onEnded={next}
            />

            <div className="fz-st-shade-top pointer-events-none absolute inset-x-0 top-0 h-28" />
            <div className="absolute inset-x-0 top-0 px-2.5 pt-2.5">
              <Bars count={contact.items.length} index={pos.i} durationMs={itemDurationMs(item)} paused={paused} restart={restart} itemId={itemId} />
              <div className="mt-2.5 flex items-center gap-2.5">
                <Avatar jid={contact.jid} name={contact.displayName} url={contact.avatarUrl} size={36} />
                <div className="min-w-0 flex-1 leading-tight">
                  <div className="truncate text-[15px] font-medium text-white">{name}</div>
                  <div className="text-[12.5px] text-white/75">{formatStatusTime(item.timestamp)}</div>
                </div>
                {!ready && <Spinner size={18} className="text-white/80" />}
                <button
                  type="button"
                  className="fz-st-ghost h-9 w-9"
                  aria-label={manualPause ? "Continuar" : "Pausar"}
                  title={manualPause ? "Continuar (Espaço)" : "Pausar (Espaço)"}
                  onClick={() => setManualPause((v) => !v)}
                >
                  {manualPause ? <IconPlay size={18} /> : <IconPause size={18} />}
                </button>
                {isVideo && (
                  <button type="button" className="fz-st-ghost h-9 w-9" aria-label={soundOn ? "Desativar som" : "Ativar som"} title={soundOn ? "Desativar som" : "Ativar som"} onClick={() => setSoundOn((v) => !v)}>
                    {soundOn ? <IconUnmuted size={19} /> : <IconMuted size={19} />}
                  </button>
                )}
                <button
                  type="button"
                  className="fz-st-ghost h-9 w-9"
                  aria-label={item.saved ? "Remover dos salvos" : "Salvar status"}
                  aria-pressed={item.saved}
                  title={item.saved ? "Salvo (fica depois das 24 h)" : "Salvar (fica depois das 24 h)"}
                  onClick={() => void toggleSave()}
                >
                  {item.saved ? <IconBookmarkFilled size={19} /> : <IconBookmark size={19} />}
                </button>
                <button
                  type="button"
                  className={cn("fz-st-ghost h-9 w-9", menuAnchor && "bg-white/15")}
                  aria-label="Mais opções"
                  aria-haspopup="menu"
                  title="Mais opções"
                  onClick={(e) => setMenuAnchor(menuAnchor ? null : e.currentTarget)}
                >
                  <IconMenu size={20} />
                </button>
              </div>
            </div>

            {item.content.type === "media" && item.content.media.caption && (
              <div className="fz-st-shade-bottom pointer-events-none absolute inset-x-0 bottom-0 px-5 pt-16 pb-5 text-center text-[15px] leading-snug text-white">
                <span className="selectable pointer-events-auto whitespace-pre-wrap" data-no-nav>
                  {item.content.media.caption}
                </span>
              </div>
            )}

            <AnimatePresence>
              {burst && (
                <motion.span
                  key={burst.n}
                  className="fz-st-emoji pointer-events-none absolute bottom-10 left-1/2 text-[64px]"
                  initial={{ opacity: 0, y: 30, x: "-50%", scale: 0.6 }}
                  animate={{ opacity: [0, 1, 1, 0], y: -120, scale: 1.15 }}
                  transition={{ duration: 0.9, ease: "easeOut" }}
                  onAnimationComplete={() => setBurst((b) => (b?.n === burst.n ? null : b))}
                >
                  {burst.emoji}
                </motion.span>
              )}
            </AnimatePresence>
          </div>

          <button
            type="button"
            className="fz-st-round h-11 w-11 shrink-0"
            aria-label="Próximo"
            title="Próximo (→)"
            onClick={(e) => (e.shiftKey ? jumpContact(1) : next())}
          >
            <IconChevronRight size={24} />
          </button>
        </div>

        <div className="relative flex h-[76px] w-full shrink-0 items-center justify-center px-4">
          {mine ? (
            <div className="flex items-center gap-6 text-[14px] text-white/80">
              <span className="flex items-center gap-2" title="O contrato do backend ainda não informa quem viu">
                <IconStatusRead size={18} />
                Visualizações indisponíveis
              </span>
              <button type="button" className="fz-st-ghost h-10 w-10" aria-label="Apagar status" title="Apagar status" onClick={() => setConfirmDelete(true)}>
                <IconDelete size={20} />
              </button>
            </div>
          ) : (
            <div className="fz-st-reply relative flex h-[52px] w-full max-w-[620px] items-center gap-1 rounded-full pr-2 pl-2">
              <button type="button" className="fz-st-ghost h-10 w-10 shrink-0 text-white/80" aria-label="Emoji" title="Emoji" onClick={() => setEmojiOpen((v) => !v)}>
                <IconEmoji size={22} />
              </button>
              <button type="button" className="fz-st-ghost h-10 w-10 shrink-0 text-white/80" aria-label="Figurinha" title="Figurinha" onClick={() => setEmojiOpen((v) => !v)}>
                <IconSticker size={21} />
              </button>
              <input
                ref={inputRef}
                value={reply}
                onChange={(e) => setReply(e.target.value)}
                onFocus={() => setTyping(true)}
                onBlur={() => setTyping(false)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    void sendReply();
                  }
                }}
                placeholder="Digite uma resposta..."
                aria-label={`Responder a ${contact.displayName}`}
                maxLength={4096}
                className="min-w-0 flex-1 bg-transparent px-2 text-[15px] text-white outline-none"
              />
              {reply.trim() ? (
                <button type="button" className="fz-st-round h-10 w-10 shrink-0 bg-[#00a884]! text-[#111b21]!" aria-label="Enviar resposta" title="Enviar (Enter)" onClick={() => void sendReply()}>
                  <IconSend size={19} />
                </button>
              ) : (
                <>
                  {QUICK_REACTIONS.map((e) => (
                    <button key={e} type="button" className="fz-st-ghost fz-st-emoji h-10 w-10 shrink-0 text-[22px]" aria-label={`Reagir com ${e}`} title={`Reagir com ${e}`} onClick={() => void react(e)}>
                      {e}
                    </button>
                  ))}
                  <button
                    type="button"
                    className={cn("fz-st-ghost h-10 w-10 shrink-0", liked.has(item.key.id) ? "text-[#ff4f6d]" : "text-white/85")}
                    aria-label={liked.has(item.key.id) ? "Remover curtida" : "Curtir"}
                    aria-pressed={liked.has(item.key.id)}
                    title="Curtir"
                    onClick={() => void toggleLike()}
                  >
                    <IconEmojiSymbols size={22} fill={liked.has(item.key.id) ? "currentColor" : "none"} />
                  </button>
                </>
              )}
              {emojiOpen && (
                <EmojiGrid
                  dark
                  className="absolute bottom-[60px] left-0"
                  onClose={() => setEmojiOpen(false)}
                  onPick={(e) => {
                    setReply((r) => r + e);
                    setEmojiOpen(false);
                    inputRef.current?.focus();
                  }}
                />
              )}
            </div>
          )}
        </div>
      </div>

      <Menu open={!!menuAnchor} anchor={menuAnchor} onClose={() => setMenuAnchor(null)} items={menuItems} label="Opções do status" width={260} />
      <ConfirmModal
        open={confirmDelete}
        onClose={() => !deleting && setConfirmDelete(false)}
        onConfirm={() => void doDelete()}
        title="Apagar este status?"
        description="Ele também será apagado para todos que o receberam."
        confirmLabel="Apagar"
        danger
        loading={deleting}
      />
    </motion.div>
  );
}

/** Barras do topo: cheias antes, a atual anima (CSS), vazias depois. */
const Bars = memo(function Bars({
  count,
  index,
  durationMs,
  paused,
  restart,
  itemId,
}: {
  count: number;
  index: number;
  durationMs: number;
  paused: boolean;
  restart: number;
  itemId: string;
}) {
  return (
    <div className="flex gap-1" aria-hidden>
      {Array.from({ length: count }, (_, i) => (
        <span key={i} className="fz-st-bar" data-state={i < index ? "done" : i === index ? "now" : "todo"}>
          {i === index ? (
            <i key={`${itemId}-${restart}`} style={{ animationDuration: `${durationMs}ms`, animationPlayState: paused ? "paused" : "running" }} />
          ) : (
            <i />
          )}
        </span>
      ))}
    </div>
  );
});

function Content({
  item,
  videoRef,
  muted,
  onReady,
  onBuffering,
  onVideoDuration,
  onEnded,
}: {
  item: StatusItem;
  videoRef: React.RefObject<HTMLVideoElement | null>;
  muted: boolean;
  /** A contagem do status só começa aqui: mídia baixada e pronta para tocar/mostrar. */
  onReady: () => void;
  onBuffering: (waiting: boolean) => void;
  onVideoDuration: (ms: number) => void;
  onEnded: () => void;
}) {
  const [failed, setFailed] = useState(false);
  const isText = item.content.type === "text";
  useEffect(() => {
    if (isText) onReady();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (item.content.type === "text") {
    const c = item.content;
    const f = statusFont(c.font);
    return (
      <div className="absolute inset-0 flex items-center justify-center px-[9%]" style={{ background: c.backgroundColor ?? "#7e57c2" }}>
        <p
          className="selectable text-center leading-[1.25] break-words whitespace-pre-wrap text-white"
          style={{ fontFamily: f.family, fontWeight: f.weight, fontSize: `${statusTextScale(c.text) * 100}cqw` }}
        >
          <RichText text={c.text} className="fz-st-text" />
        </p>
      </div>
    );
  }

  const m = item.content.media;
  const video = m.kind === "video" || m.kind === "gif";
  if (video && m.localUrl && !failed) {
    return (
      <video
        ref={videoRef}
        src={m.localUrl}
        poster={m.thumbnail ?? undefined}
        className="absolute inset-0 h-full w-full object-contain"
        muted={muted || m.kind === "gif"}
        playsInline
        preload="auto"
        onLoadedMetadata={(e) => {
          const d = e.currentTarget.duration;
          if (Number.isFinite(d) && d > 0) onVideoDuration(Math.min(60_000, Math.round(d * 1000)));
        }}
        // Pronto só com dados suficientes para tocar sem engasgar logo no começo.
        onCanPlayThrough={onReady}
        onWaiting={() => onBuffering(true)}
        onStalled={() => onBuffering(true)}
        onPlaying={() => {
          onBuffering(false);
          onReady();
        }}
        onEnded={onEnded}
        onError={() => {
          setFailed(true);
          onBuffering(false);
          onReady();
        }}
      />
    );
  }

  const downloaded = !!m.localUrl && !failed;
  const src = m.localUrl ?? m.thumbnail;
  return (
    <div className="absolute inset-0 flex items-center justify-center">
      {src && !failed ? (
        <img
          src={src}
          alt={m.caption ?? ""}
          draggable={false}
          decoding="async"
          className={cn("h-full w-full object-contain", !downloaded && "scale-105 blur-md")}
          // A miniatura borrada não conta como pronta: o tempo só corre com a foto real.
          onLoad={downloaded ? onReady : undefined}
          onError={() => {
            setFailed(true);
            onReady();
          }}
        />
      ) : null}
      {failed && <ReadyNow onReady={onReady} />}
      {!downloaded && <MissingMedia item={item} video={video} failed={failed} onFailed={() => setFailed(true)} />}
    </div>
  );
}

function ReadyNow({ onReady }: { onReady: () => void }) {
  useEffect(onReady, [onReady]);
  return null;
}

function MissingMedia({ item, video, failed, onFailed }: { item: StatusItem; video: boolean; failed: boolean; onFailed: () => void }) {
  useEffect(() => {
    if (failed) return;
    const key = item.key;
    let off: (() => void) | null = null;
    let alive = true;
    void section()
      .onEvent((e) => {
        if (e.type === "mediaFailed" && e.key.id === key.id && e.key.chat === key.chat) onFailed();
      })
      .then((f) => (alive ? (off = f) : f()));
    void section()
      .api.downloadMedia(key)
      .catch(() => onFailed());
    return () => {
      alive = false;
      off?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [item.key, failed]);
  return (
    <div className="absolute inset-x-0 top-1/2 flex -translate-y-1/2 flex-col items-center gap-3 text-center text-[14px] text-white/85">
      {failed ? (
        <span className="rounded-full bg-black/45 px-4 py-2">Não foi possível abrir esta mídia</span>
      ) : (
        <span className="flex items-center gap-2 rounded-full bg-black/45 px-4 py-2">
          <span className="inline-block h-4 w-4 animate-spin rounded-full border-2 border-white/30 border-t-white" aria-hidden />
          {video ? "Baixando vídeo…" : "Baixando foto…"}
        </span>
      )}
    </div>
  );
}

