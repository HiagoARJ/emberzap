// Pré-visualização dos anexos antes de enviar: o selecionado em destaque, legenda por anexo,
// faixa de miniaturas e "Enviar" (um `sendMedia` por arquivo).
import { motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { IconAdd, IconClose, IconDocument, IconSend } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Jid } from "@/lib/types";
import { attachFiles, pickNative } from "./attachments";
import { backend } from "./backend";
import { fileSize } from "./labels";
import { extColor, extOf, MEDIA_LABEL } from "./messages";
import { clearAttachments, expectOwnMessage, removeAttachment, setCaption, useChatStore, type Attachment } from "./store";
import { overlayOpen } from "./ui";
import { IconButton } from "@/components";

function Big({ a }: { a: Attachment }) {
  if (a.previewUrl && (a.kind === "image" || a.kind === "sticker")) return <img src={a.previewUrl} alt={a.name} className="fz-attach-big" draggable={false} />;
  if (a.previewUrl && a.kind === "video") return <video src={a.previewUrl} className="fz-attach-big" controls />;
  const ext = extOf(a.name);
  return (
    <div className="fz-attach-doc">
      <span className="fz-doc-icon is-big" style={{ background: extColor(ext) }}>
        {ext ? <span className="fz-doc-ext">{ext.slice(0, 4)}</span> : <IconDocument size={32} />}
      </span>
      <div className="mt-4 max-w-[420px] truncate text-[17px] text-fg">{a.name}</div>
      <div className="mt-1 text-[14px] text-muted">
        {MEDIA_LABEL[a.kind]}
        {a.size ? ` · ${fileSize(a.size)}` : ""}
      </div>
      <div className="mt-6 text-[14px] text-muted">Sem pré-visualização disponível</div>
    </div>
  );
}

export function AttachmentPreview({ jid, title }: { jid: Jid; title: string }) {
  const attachments = useChatStore((s) => s.attachments);
  const [selected, setSelected] = useState(attachments[0]?.id ?? null);
  const [sending, setSending] = useState(false);
  const sendingRef = useRef(false);
  const caption = useRef<HTMLInputElement>(null);
  const more = useRef<HTMLInputElement>(null);
  const current = attachments.find((a) => a.id === selected) ?? attachments[0] ?? null;

  useEffect(() => {
    caption.current?.focus();
  }, [current?.id]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !overlayOpen()) {
        e.preventDefault();
        clearAttachments();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const send = async () => {
    // A lista sai da loja e é esvaziada na mesma hora: um segundo Enter (tecla repetida, ou
    // Enter + clique) antes de redesenhar lia a lista antiga do closure e mandava tudo de novo.
    const list = [...useChatStore.getState().attachments];
    if (sendingRef.current || !list.length) return;
    sendingRef.current = true;
    setSending(true);
    clearAttachments();
    expectOwnMessage();
    for (const a of list) {
      try {
        await backend.api.sendMedia(jid, a.path, a.kind, a.caption.trim() || null);
      } catch (e) {
        toast.error(`Não deu para enviar ${a.name}`, { description: errorMessage(e) });
      }
    }
  };

  const addMore = () => {
    if (backend.native) void pickNative("media");
    else more.current?.click();
  };

  if (!current) return null;

  return (
    <motion.div
      className="fz-attach"
      role="dialog"
      aria-label={`Enviar anexos para ${title}`}
      initial={{ opacity: 0, y: 24 }}
      animate={{ opacity: 1, y: 0 }}
      exit={{ opacity: 0, y: 24 }}
      transition={{ type: "spring", stiffness: 420, damping: 36 }}
    >
      <div className="fz-attach-head">
        <IconButton icon={IconClose} label="Cancelar (Esc)" size={40} onClick={clearAttachments} />
        <div className="min-w-0 truncate text-[15px] text-fg">
          {current.name}
          {current.size ? <span className="text-muted"> · {fileSize(current.size)}</span> : null}
        </div>
      </div>
      <div className="fz-attach-stage">
        <Big a={current} />
      </div>
      <div className="fz-attach-caption">
        <input
          ref={caption}
          value={current.caption}
          onChange={(e) => setCaption(current.id, e.target.value)}
          placeholder={current.kind === "sticker" ? "Figurinhas não têm legenda" : "Adicione uma legenda…"}
          disabled={current.kind === "sticker"}
          aria-label="Legenda"
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void send();
            }
          }}
        />
      </div>
      <div className="fz-attach-foot">
        <div className="fz-attach-strip" role="listbox" aria-label="Anexos">
          {attachments.map((a) => (
            <div key={a.id} className="relative shrink-0">
              <button
                type="button"
                role="option"
                aria-selected={a.id === current.id}
                className={a.id === current.id ? "fz-attach-thumb is-selected" : "fz-attach-thumb"}
                onClick={() => setSelected(a.id)}
                title={a.name}
              >
                {a.previewUrl && a.kind !== "video" ? (
                  <img src={a.previewUrl} alt="" draggable={false} />
                ) : (
                  <span className="fz-attach-thumb-ext" style={{ background: extColor(extOf(a.name)) }}>
                    {extOf(a.name).slice(0, 4) || "?"}
                  </span>
                )}
              </button>
              <button type="button" className="fz-attach-remove" aria-label={`Remover ${a.name}`} title="Remover" onClick={() => removeAttachment(a.id)}>
                <IconClose size={12} />
              </button>
            </div>
          ))}
          <button type="button" className="fz-attach-thumb is-add" aria-label="Adicionar arquivo" title="Adicionar arquivo" onClick={addMore}>
            <IconAdd size={24} />
          </button>
          <input
            ref={more}
            type="file"
            hidden
            multiple
            onChange={(e) => {
              const files = Array.from(e.target.files ?? []);
              e.target.value = "";
              void attachFiles(files);
            }}
          />
        </div>
        <button type="button" className="fz-attach-send" onClick={() => void send()} disabled={sending} aria-label={attachments.length > 1 ? `Enviar ${attachments.length} arquivos` : "Enviar"} title="Enviar">
          <IconSend size={26} />
          {attachments.length > 1 && <span className="fz-attach-count">{attachments.length}</span>}
        </button>
      </div>
    </motion.div>
  );
}
