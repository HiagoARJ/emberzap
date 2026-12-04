/**
 * Publicar status: editor de texto em tela cheia e prévia de foto/vídeo com legenda.
 *
 *   <StatusComposer />   // monte uma vez (o StatusPanel já monta); abre com openTextComposer()/openMediaComposer()
 */
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { toast } from "sonner";
import { Spinner } from "@/components/Spinner";
import { IconClose, IconEmoji, IconPalette, IconSend } from "@/icons";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/ipc";
import { section } from "./backend";
import { EmojiGrid } from "./EmojiGrid";
import { STATUS_COLORS, STATUS_FONTS, statusFont, statusTextScale } from "./fonts";
import { closeComposer, useStatusComposer } from "./store";
import "./status.css";

const MAX_TEXT = 700;

export function StatusComposer() {
  const mode = useStatusComposer((s) => s.mode);
  if (typeof document === "undefined") return null;
  return createPortal(
    <AnimatePresence>
      {mode === "text" && <TextComposer key="text" />}
      {mode === "media" && <MediaComposer key="media" />}
    </AnimatePresence>,
    document.body,
  );
}

function useEscape(onEscape: () => void, enabled = true) {
  const ref = useRef(onEscape);
  ref.current = onEscape;
  useEffect(() => {
    if (!enabled) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector('[aria-modal="true"]')) return;
      e.preventDefault();
      ref.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [enabled]);
}

function TextComposer() {
  const [text, setText] = useState("");
  const [color, setColor] = useState(0);
  const [font, setFont] = useState(0);
  const [emoji, setEmoji] = useState(false);
  const [sending, setSending] = useState(false);
  const area = useRef<HTMLTextAreaElement>(null);
  const bg = STATUS_COLORS[color % STATUS_COLORS.length]!;
  const f = statusFont(font);
  const nextFont = STATUS_FONTS[(font + 1) % STATUS_FONTS.length]!;
  const len = [...text].length;
  const canSend = text.trim().length > 0 && len <= MAX_TEXT && !sending;

  useEscape(() => !sending && closeComposer(), !emoji);
  useEffect(() => {
    const t = setTimeout(() => area.current?.focus(), 30);
    return () => clearTimeout(t);
  }, []);

  const send = async () => {
    if (!canSend) return;
    setSending(true);
    try {
      await section().api.postTextStatus(text.trim(), bg, font);
      toast.success("Status publicado");
      closeComposer();
    } catch (e) {
      toast.error("Não foi possível publicar", { description: errorMessage(e) });
      setSending(false);
    }
  };

  const insert = (e: string) => {
    const el = area.current;
    const start = el?.selectionStart ?? text.length;
    const end = el?.selectionEnd ?? text.length;
    const next = text.slice(0, start) + e + text.slice(end);
    setText(next);
    setEmoji(false);
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(start + e.length, start + e.length);
    });
  };

  return (
    <motion.div
      className="fz-st-overlay flex flex-col"
      style={{ background: bg, transition: "background-color .25s" }}
      role="dialog"
      aria-label="Status de texto"
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
    >
      <div className="flex h-16 shrink-0 items-center gap-2 px-4">
        <button type="button" className="fz-st-ghost h-11 w-11" aria-label="Fechar" title="Fechar (Esc)" onClick={closeComposer} disabled={sending}>
          <IconClose size={24} />
        </button>
        <div className="flex-1" />
        <div className="relative">
          <button type="button" className="fz-st-ghost h-11 w-11" aria-label="Emoji" title="Emoji" onClick={() => setEmoji((v) => !v)}>
            <IconEmoji size={24} />
          </button>
          {emoji && <EmojiGrid dark className="absolute top-12 right-0" onClose={() => setEmoji(false)} onPick={insert} />}
        </div>
        <button
          type="button"
          className="fz-st-ghost h-11 w-11 text-[22px]"
          aria-label={`Fonte: ${f.label}. Trocar para ${nextFont.label}`}
          title={`Fonte: ${f.label}`}
          style={{ fontFamily: nextFont.family, fontWeight: nextFont.weight }}
          onClick={() => setFont((n) => (n + 1) % STATUS_FONTS.length)}
        >
          T
        </button>
        <button type="button" className="fz-st-ghost h-11 w-11" aria-label="Trocar a cor do fundo" title="Cor do fundo" onClick={() => setColor((n) => (n + 1) % STATUS_COLORS.length)}>
          <IconPalette size={24} />
        </button>
      </div>

      <div className="flex min-h-0 flex-1 items-center justify-center overflow-y-auto px-[8vw]" style={{ containerType: "inline-size" }} onClick={() => area.current?.focus()}>
        <textarea
          ref={area}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              void send();
            }
          }}
          placeholder="Digite um status"
          aria-label="Texto do status"
          rows={1}
          className="fz-st-compose-text leading-[1.25]"
          style={{ fontFamily: f.family, fontWeight: f.weight, fontSize: `min(${statusTextScale(text || "Digite um status") * 100 * 0.62}cqw, 64px)` }}
        />
      </div>

      <div className="flex h-24 shrink-0 items-center justify-between px-8">
        <div className="flex gap-1.5" aria-hidden>
          {STATUS_COLORS.slice(0, 8).map((c, i) => (
            <span key={c} className={cn("h-2 w-2 rounded-full", i === color % 8 ? "bg-white" : "bg-white/40")} />
          ))}
        </div>
        <span className={cn("text-[13px] tabular-nums", len > MAX_TEXT ? "text-[#ffd2d2]" : "text-white/70")}>{len > MAX_TEXT * 0.8 ? `${len}/${MAX_TEXT}` : ""}</span>
        <button
          type="button"
          className="flex h-14 w-14 items-center justify-center rounded-full bg-[#00a884] text-[#111b21] shadow-lg transition-[filter,opacity] hover:brightness-110 disabled:opacity-40"
          aria-label="Publicar status"
          title="Publicar (Enter)"
          disabled={!canSend}
          onClick={() => void send()}
        >
          {sending ? <Spinner size={22} /> : <IconSend size={24} />}
        </button>
      </div>
    </motion.div>
  );
}

function MediaComposer() {
  const media = useStatusComposer((s) => s.media);
  const [caption, setCaption] = useState("");
  const [sending, setSending] = useState(false);
  const [emoji, setEmoji] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEscape(() => !sending && closeComposer(), !emoji);
  useEffect(() => {
    const t = setTimeout(() => input.current?.focus(), 30);
    return () => clearTimeout(t);
  }, []);
  if (!media) return null;

  const send = async () => {
    if (sending) return;
    setSending(true);
    try {
      await section().api.postMediaStatus(media.path, caption.trim() || null);
      toast.success("Status publicado");
      closeComposer();
    } catch (e) {
      toast.error("Não foi possível publicar", { description: errorMessage(e) });
      setSending(false);
    }
  };

  return (
    <motion.div
      className="fz-st-overlay flex flex-col"
      role="dialog"
      aria-label="Publicar foto ou vídeo"
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.16 }}
    >
      <div className="flex h-16 shrink-0 items-center gap-3 px-4">
        <button type="button" className="fz-st-ghost h-11 w-11" aria-label="Fechar" title="Fechar (Esc)" onClick={closeComposer} disabled={sending}>
          <IconClose size={24} />
        </button>
        <span className="min-w-0 flex-1 truncate text-[15px] text-white/80">{media.name}</span>
      </div>
      <div className="flex min-h-0 flex-1 items-center justify-center px-6 pb-4">
        {media.kind === "video" ? (
          <video src={media.url} controls autoPlay muted className="max-h-full max-w-full rounded-lg bg-black" />
        ) : (
          <img src={media.url} alt="" draggable={false} className="max-h-full max-w-full rounded-lg object-contain" />
        )}
      </div>
      <div className="flex shrink-0 items-center justify-center gap-3 px-6 pb-6">
        <div className="fz-st-reply relative flex h-[52px] w-full max-w-[640px] items-center gap-1 rounded-full px-2">
          <button type="button" className="fz-st-ghost h-10 w-10 shrink-0 text-white/80" aria-label="Emoji" title="Emoji" onClick={() => setEmoji((v) => !v)}>
            <IconEmoji size={22} />
          </button>
          <input
            ref={input}
            value={caption}
            onChange={(e) => setCaption(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                void send();
              }
            }}
            maxLength={1024}
            placeholder="Adicione uma legenda..."
            aria-label="Legenda"
            className="fz-st-caption min-w-0 flex-1 bg-transparent px-2 text-[15px] text-white outline-none"
          />
          {emoji && (
            <EmojiGrid
              dark
              className="absolute bottom-[60px] left-0"
              onClose={() => setEmoji(false)}
              onPick={(e) => {
                setCaption((c) => c + e);
                setEmoji(false);
                input.current?.focus();
              }}
            />
          )}
        </div>
        <button
          type="button"
          className="flex h-[52px] w-[52px] shrink-0 items-center justify-center rounded-full bg-[#00a884] text-[#111b21] transition-[filter] hover:brightness-110 disabled:opacity-50"
          aria-label="Publicar status"
          title="Publicar (Enter)"
          disabled={sending}
          onClick={() => void send()}
        >
          {sending ? <Spinner size={22} /> : <IconSend size={22} />}
        </button>
      </div>
    </motion.div>
  );
}
