// Compositor: campo que cresce, resposta/edição, emoji, anexos, "digitando…" e mensagem de voz.
// Rascunho por conversa: o texto é salvo ao desmontar (a casca troca de conversa pela `key`).
import { AnimatePresence, motion } from "motion/react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { IconAdd, IconCamera, IconClose, IconDelete, IconDocument, IconMedia, IconMic, IconCheck, IconSend, IconSticker } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Jid, Participant } from "@/lib/types";
import { applyMentions, matchParticipants, mentionQueryAt, type MentionQuery } from "./mentions";
import { MentionList } from "./MentionList";
import { ACCEPT, attachFiles, pickNative, type PickKind } from "./attachments";
import { backend } from "./backend";
import { ExpressionPicker } from "./picker";
import { duration, senderColor } from "./labels";
import { canEdit, messageById } from "./messages";
import { isLoadableSrc, SafeImg } from "./Media";
import { bareJid, cancelEdit, cancelReply, drafts, expectOwnMessage, setRecording, startEdit, useChatStore } from "./store";
import { cx, overlayOpen } from "./ui";
import { PreviewLine } from "./Preview";
import { TypingNotifier } from "./typing";
import { useEnterToSend } from "./settings";
import { IconButton, Menu } from "@/components";

const MAX_LINES = 6;
const LINE_HEIGHT = 20;
/** Segurar o microfone além disso e soltar envia direto (gesto de "apertar e falar"). */
const HOLD_TO_SEND_MS = 600;

export function Composer({ jid }: { jid: Jid }) {
  const reply = useChatStore((s) => s.reply);
  const editing = useChatStore((s) => s.editing);
  const recording = useChatStore((s) => s.recording);
  const focusToken = useChatStore((s) => s.focusComposer);
  const enterToSend = useEnterToSend();

  const [text, setText] = useState(() => drafts.get(jid)?.text ?? "");
  const textRef = useRef(text);
  textRef.current = text;
  const stash = useRef<string | null>(null);
  const area = useRef<HTMLTextAreaElement>(null);
  const typing = useRef<TypingNotifier | null>(null);
  typing.current ??= new TypingNotifier((on) => void backend.api.setTyping(jid, on).catch(() => undefined));

  const [emojiOpen, setEmojiOpen] = useState(false);
  const [everOpened, setEverOpened] = useState(false);
  const [attachOpen, setAttachOpen] = useState(false);
  const emojiBtn = useRef<HTMLButtonElement>(null);
  const attachBtn = useRef<HTMLButtonElement>(null);
  const inputs = useRef<Partial<Record<PickKind, HTMLInputElement | null>>>({});

  // Desmontar = trocar de conversa: guarda o rascunho, desliga "digitando…" e descarta gravação.
  useEffect(() => {
    return () => {
      typing.current?.stop();
      const s = useChatStore.getState();
      const draftText = stash.current ?? textRef.current;
      if (draftText.trim() || s.reply) drafts.set(jid, { text: draftText, reply: s.reply });
      else drafts.delete(jid);
      if (s.recording) {
        setRecording(null);
        void backend.api.voiceStop(null).catch(() => undefined);
      }
    };
  }, [jid]);

  useEffect(() => {
    area.current?.focus();
  }, [focusToken]);

  // Entrar em edição troca o texto do campo pelo da mensagem e guarda o rascunho; sair devolve.
  const editKey = editing?.key.id;
  useEffect(() => {
    if (editing) {
      stash.current ??= textRef.current;
      setText(editing.original);
      requestAnimationFrame(() => {
        const el = area.current;
        if (el) el.setSelectionRange(el.value.length, el.value.length);
      });
    } else if (stash.current !== null) {
      setText(stash.current);
      stash.current = null;
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [editKey]);

  useLayoutEffect(() => {
    const el = area.current;
    if (!el) return;
    el.style.height = "0px";
    const max = MAX_LINES * LINE_HEIGHT + 18;
    el.style.height = `${Math.min(el.scrollHeight, max)}px`;
    el.style.overflowY = el.scrollHeight > max ? "auto" : "hidden";
  }, [text, recording]);

  // Menções: só em grupo. A lista aparece ao digitar "@"; o que foi escolhido fica em `chosen`
  // ("@Nome" → JID) até o envio trocar pelo número.
  const isGroup = jid.endsWith("@g.us");
  const [participants, setParticipants] = useState<Participant[] | null>(null);
  const [mention, setMention] = useState<MentionQuery | null>(null);
  const [mentionIndex, setMentionIndex] = useState(0);
  const chosen = useRef(new Map<string, Jid>());
  const loadingParticipants = useRef(false);
  const mentionItems = mention && participants ? matchParticipants(participants, mention.query).slice(0, 50) : [];
  const mentionOpen = mentionItems.length > 0;

  const syncMention = (value: string, caret: number | null) => {
    if (!isGroup || caret === null || useChatStore.getState().editing) return setMention(null);
    const q = mentionQueryAt(value, caret);
    setMention(q);
    setMentionIndex(0);
    if (q && !participants && !loadingParticipants.current) {
      loadingParticipants.current = true;
      backend.api.groupParticipants(jid).then(
        (list) => setParticipants(Array.isArray(list) ? list : []),
        () => {
          loadingParticipants.current = false;
        },
      );
    }
  };

  const pickMention = (p: Participant) => {
    const el = area.current;
    if (!mention || !el) return;
    const caret = el.selectionStart ?? text.length;
    const label = p.name.startsWith("+") ? p.jid.split("@")[0]! : p.name;
    const inserted = `@${label} `;
    const next = text.slice(0, mention.start) + inserted + text.slice(caret);
    chosen.current.set(label, p.jid);
    setText(next);
    setMention(null);
    requestAnimationFrame(() => {
      el.focus();
      const at = mention.start + inserted.length;
      el.setSelectionRange(at, at);
    });
  };

  const onChange = (value: string, caret?: number | null) => {
    setText(value);
    if (!useChatStore.getState().editing) typing.current?.input(value.trim().length > 0);
    syncMention(value, caret ?? null);
  };

  const insertAtCaret = (s: string) => {
    const el = area.current;
    if (!el) {
      onChange(text + s);
      return;
    }
    const start = el.selectionStart ?? text.length;
    const end = el.selectionEnd ?? text.length;
    const next = text.slice(0, start) + s + text.slice(end);
    onChange(next);
    requestAnimationFrame(() => {
      el.focus();
      el.setSelectionRange(start + s.length, start + s.length);
    });
  };

  const submit = useCallback(async () => {
    const body = textRef.current.trim();
    const s = useChatStore.getState();
    if (s.editing) {
      const { key, original } = s.editing;
      cancelEdit();
      if (body && body !== original.trim()) {
        backend.api.edit(key, body).catch((e) => toast.error("Não deu para editar a mensagem", { description: errorMessage(e) }));
      }
      return;
    }
    if (!body) return;
    const quoted = s.reply?.key ?? null;
    const before = textRef.current;
    const outgoing = applyMentions(body, chosen.current);
    chosen.current.clear();
    setMention(null);
    setText("");
    cancelReply();
    drafts.delete(jid);
    typing.current?.stop();
    expectOwnMessage();
    try {
      await backend.api.sendText(jid, outgoing, quoted);
    } catch (e) {
      setText((cur) => (cur ? cur : before));
      toast.error("Não deu para enviar a mensagem", { description: errorMessage(e) });
    }
  }, [jid]);

  const editLastOwn = () => {
    const { messages } = useChatStore.getState();
    const now = Date.now() / 1000;
    for (let i = messages.length - 1; i >= 0; i--) {
      const m = messages[i]!;
      if (m.key.fromMe && m.content.type === "text") {
        if (canEdit(m, now)) startEdit(m.key, m.content.text);
        return;
      }
    }
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return;
    // Lista de menções aberta: setas escolhem, Enter/Tab mencionam, Esc fecha.
    if (mentionOpen) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const step = e.key === "ArrowDown" ? 1 : -1;
        setMentionIndex((i) => (i + step + mentionItems.length) % mentionItems.length);
        return;
      }
      if ((e.key === "Enter" && !e.shiftKey) || e.key === "Tab") {
        e.preventDefault();
        pickMention(mentionItems[Math.min(mentionIndex, mentionItems.length - 1)]!);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        setMention(null);
        return;
      }
    }
    if (e.key === "Enter" && (e.ctrlKey || e.metaKey || (enterToSend && !e.shiftKey))) {
      e.preventDefault();
      void submit();
    } else if (e.key === "Escape") {
      const s = useChatStore.getState();
      if (s.editing) {
        e.preventDefault();
        cancelEdit();
      } else if (s.reply) {
        e.preventDefault();
        cancelReply();
      }
    } else if (e.key === "ArrowUp" && !text && !useChatStore.getState().editing) {
      e.preventDefault();
      editLastOwn();
    }
  };

  const onPaste = (e: React.ClipboardEvent) => {
    const files = Array.from(e.clipboardData.files);
    if (!files.length) return;
    e.preventDefault();
    void attachFiles(files);
  };

  // O `<input type=file>` precisa ser clicado ainda dentro do gesto do usuário: no navegador vai
  // direto; só o app (diálogo nativo) passa pelo `await`.
  const pick = (kind: PickKind) => {
    setAttachOpen(false);
    if (backend.native) void pickNative(kind);
    else inputs.current[kind]?.click();
  };

  const hasText = text.trim().length > 0;

  const contextColor = editing ? "var(--accent)" : reply ? (reply.own ? "var(--accent)" : senderColor(bareJid(reply.sender))) : undefined;

  return (
    <footer className="fz-composer">
      {mentionOpen && <MentionList items={mentionItems} active={Math.min(mentionIndex, mentionItems.length - 1)} onPick={pickMention} onHover={setMentionIndex} />}
      <div className="fz-composer-row">
        <div className={cx("fz-pill", (reply || editing) && "has-context", recording && "is-recording")}>
          <AnimatePresence initial={false}>
            {(reply || editing) && (
              <motion.div
                key={editing ? "edit" : "reply"}
                className="fz-context-bar"
                initial={{ height: 0, opacity: 0 }}
                animate={{ height: "auto", opacity: 1 }}
                exit={{ height: 0, opacity: 0 }}
                transition={{ duration: 0.16 }}
              >
                <div className="fz-context-inner" style={{ ["--q" as string]: contextColor }}>
                  <div className="min-w-0 flex-1">
                    <div className="fz-quote-name">{editing ? "Editando mensagem" : reply!.fromChat ? `Respondendo em particular a ${reply!.name} · ${reply!.fromChat.name}` : `Respondendo a ${reply!.name}`}</div>
                    {editing ? <PreviewLine summary={{ kind: "text", text: editing.original }} className="fz-quote-text" /> : <PreviewLine summary={reply!.summary} className="fz-quote-text" />}
                  </div>
                  {!editing && reply && <ReplyThumb id={reply.key.id} />}
                  <IconButton icon={IconClose} label={editing ? "Cancelar edição (Esc)" : "Cancelar resposta (Esc)"} size={30} iconSize={17} onClick={() => (editing ? cancelEdit() : cancelReply())} />
                </div>
              </motion.div>
            )}
          </AnimatePresence>
          <div className="fz-pill-row">
            {recording ? (
              <RecordingBar />
            ) : (
              <>
                <IconButton
                  ref={attachBtn}
                  icon={IconAdd}
                  label="Anexar"
                  size={40}
                  iconSize={24}
                  className={cx("fz-attach-btn", attachOpen && "is-open")}
                  active={attachOpen}
                  aria-haspopup="menu"
                  aria-expanded={attachOpen}
                  onClick={() => setAttachOpen((v) => !v)}
                  disabled={!!editing}
                />
                <IconButton ref={emojiBtn} icon={IconSticker} label="Emoji, GIFs e figurinhas" size={40} iconSize={23} active={emojiOpen} aria-haspopup="dialog" onClick={() => (setEverOpened(true), setEmojiOpen((v) => !v))} />
                <div className="fz-input">
                  <textarea
                    ref={area}
                    rows={1}
                    value={text}
                    placeholder={editing ? "Editar mensagem" : "Digite uma mensagem"}
                    aria-label="Mensagem"
                    spellCheck
                    onChange={(e) => onChange(e.target.value, e.target.selectionStart)}
                    onKeyDown={onKeyDown}
                    onPaste={onPaste}
                    onSelect={(e) => {
                      // Cursor andou (clique, setas): reavalia o "@" sem perder a escolha atual.
                      const q = isGroup ? mentionQueryAt(e.currentTarget.value, e.currentTarget.selectionStart ?? 0) : null;
                      if (q?.start !== mention?.start || q?.query !== mention?.query) syncMention(e.currentTarget.value, e.currentTarget.selectionStart);
                    }}
                    onBlur={() => {
                      typing.current?.input(false);
                      setMention(null);
                    }}
                  />
                </div>
              </>
            )}
          </div>
        </div>
        {recording ? (
          <IconButton icon={IconSend} label="Enviar mensagem de voz" size={44} iconSize={22} className="fz-round-btn is-send" onClick={() => stopRecording(jid)} disabled={recording.starting} />
        ) : hasText || editing ? (
          <IconButton
            icon={editing ? IconCheck : IconSend}
            label={editing ? "Salvar edição" : "Enviar"}
            size={44}
            iconSize={22}
            className="fz-round-btn is-send"
            onClick={() => void submit()}
            disabled={!hasText}
          />
        ) : (
          <MicButton />
        )}
      </div>

      {/* Painel de expressões (Emoji | GIF | Figurinhas): montado na 1ª abertura e depois só
          oculto, para abrir na hora; abre na última aba usada. */}
      {everOpened && (
        <ExpressionPicker
          open={emojiOpen}
          anchorEl={emojiBtn.current}
          gap={14}
          chat={jid}
          anchor="composer"
          quoted={reply?.key ?? null}
          onEmoji={insertAtCaret}
          onClose={() => setEmojiOpen(false)}
        />
      )}
      <Menu
        open={attachOpen}
        onClose={() => setAttachOpen(false)}
        anchor={attachBtn.current}
        align="start"
        label="Anexar"
        width={232}
        items={[
          { label: "Documento", icon: IconDocument, onSelect: () => void pick("document") },
          { label: "Fotos e vídeos", icon: IconMedia, onSelect: () => void pick("media") },
          { label: "Câmera", icon: IconCamera, onSelect: () => undefined, disabled: true, note: "use o celular" },
          { label: "Figurinha", icon: IconSticker, onSelect: () => void pick("sticker") },
        ]}
      />
      {(["media", "document", "sticker"] as const).map((k) => (
        <input
          key={k}
          ref={(el) => {
            inputs.current[k] = el;
          }}
          type="file"
          hidden
          multiple={k !== "sticker"}
          accept={ACCEPT[k] || undefined}
          onChange={(e) => {
            const files = Array.from(e.target.files ?? []);
            e.target.value = "";
            void attachFiles(files, k);
          }}
        />
      ))}
    </footer>
  );
}

/** Miniatura da foto/vídeo/figurinha a que se responde, no canto da barra (como no WhatsApp). */
function ReplyThumb({ id }: { id: string }) {
  const src = useChatStore((s) => {
    const m = messageById(s.messages, id);
    if (m?.content.type !== "media") return null;
    const media = m.content.media;
    if (media.kind !== "image" && media.kind !== "video" && media.kind !== "gif" && media.kind !== "sticker") return null;
    if (isLoadableSrc(media.thumbnail)) return media.thumbnail;
    return media.kind === "image" || media.kind === "sticker" ? media.localUrl : null;
  });
  return <SafeImg className="fz-context-thumb" src={src} alt="" fallback={null} />;
}

async function startRecording() {
  setRecording({ starting: true, level: 0, elapsedMs: 0, levels: [] });
  try {
    await backend.api.voiceStart();
  } catch (e) {
    setRecording(null);
    toast.error("Não deu para gravar", { description: errorMessage(e) });
  }
}

function stopRecording(jid: Jid | null) {
  setRecording(null);
  backend.api
    .voiceStop(jid)
    .then(() => jid && expectOwnMessage())
    .catch((e) => toast.error(jid ? "Não deu para enviar o áudio" : "Não deu para descartar o áudio", { description: errorMessage(e) }));
}

function MicButton() {
  const jid = useChatStore((s) => s.jid);
  return (
    <IconButton
      icon={IconMic}
      size={44}
      iconSize={22}
      className="fz-round-btn is-mic"
      label="Gravar mensagem de voz (clique, ou segure e solte para enviar)"
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        const down = Date.now();
        // O botão some ao começar a gravar; quem ouve o soltar é a janela.
        window.addEventListener(
          "pointerup",
          () => {
            const rec = useChatStore.getState().recording;
            if (rec && jid && Date.now() - down >= HOLD_TO_SEND_MS) stopRecording(jid);
          },
          { once: true },
        );
        void startRecording();
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          void startRecording();
        }
      }}
    />
  );
}

/** Dentro da pílula enquanto grava; o botão de enviar fica fora dela, no lugar do microfone. */
function RecordingBar() {
  const rec = useChatStore((s) => s.recording)!;
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !overlayOpen()) {
        e.preventDefault();
        stopRecording(null);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  const levels = rec.levels.length ? rec.levels : [0];
  return (
    <div className="fz-recording" role="group" aria-label="Gravando mensagem de voz">
      <IconButton icon={IconDelete} label="Descartar gravação (Esc)" size={40} iconSize={22} onClick={() => stopRecording(null)} />
      <span className="fz-rec-dot" aria-hidden />
      <span className="w-12 text-[15px] text-fg tabular-nums" aria-live="off">
        {duration(rec.elapsedMs / 1000)}
      </span>
      <span className="fz-rec-levels" aria-hidden>
        {Array.from({ length: 48 }, (_, i) => {
          const v = levels[levels.length - 48 + i] ?? 0;
          return <span key={i} style={{ height: `${Math.max(8, Math.min(1, v) * 100)}%` }} />;
        })}
      </span>
      <span className="flex-1" />
      {rec.starting && <span className="pr-3 text-[13px] text-muted">Iniciando…</span>}
    </div>
  );
}
