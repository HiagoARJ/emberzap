// Visualizador em tela cheia da galeria. O do chat (`chat/ImageViewer.tsx`) depende da store da
// conversa aberta, então este é próprio e simples: imagem/figurinha/GIF/vídeo, setas entre os
// itens carregados (pedindo mais perto do fim), "Ir para a mensagem", abrir/mostrar/baixar, Esc.
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { toast } from "sonner";
import { Avatar, Button, IconButton, Spinner } from "@/components";
import { IconChats, IconChevronLeft, IconChevronRight, IconClose, IconDownload, IconExternal, IconFolder, IconPlay } from "@/icons";
import { formatBytes, formatClock, formatDayLabel } from "@/lib/format";
import { errorMessage } from "@/lib/ipc";
import type { GalleryItem, MessageKey } from "@/lib/types";
import { backend } from "./backend";
import { itemId } from "./model";

export interface ViewerProps {
  items: readonly GalleryItem[];
  index: number | null;
  showChat: boolean;
  downloading: ReadonlySet<string>;
  done: boolean;
  onIndex: (index: number | null) => void;
  onLoadMore: () => void;
  onDownload: (key: MessageKey) => void;
  onOpenMessage: (key: MessageKey) => void;
}

export function Viewer(p: ViewerProps) {
  const item = p.index != null ? p.items[p.index] : undefined;
  return createPortal(
    <AnimatePresence>{item && <Stage key="viewer" {...p} index={p.index!} item={item} />}</AnimatePresence>,
    document.body,
  );
}

function Stage({ items, index, item, showChat, downloading, done, onIndex, onLoadMore, onDownload, onOpenMessage }: ViewerProps & { index: number; item: GalleryItem }) {
  const m = item.media!;
  const id = itemId(item.key);
  const busy = downloading.has(id);
  const total = items.length;
  const live = useRef({ index, total, onIndex });
  live.current = { index, total, onIndex };

  // Perto do fim do que está carregado, já pede a próxima página.
  useEffect(() => {
    if (!done && index >= total - 6) onLoadMore();
  }, [index, total, done, onLoadMore]);

  // Abrir uma foto não baixada baixa a original, como no WhatsApp (vídeo só quando pedir).
  useEffect(() => {
    if (!m.localUrl && (m.kind === "image" || m.kind === "sticker" || m.kind === "gif")) onDownload(item.key);
  }, [id, m.localUrl, m.kind, item.key, onDownload]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { index: i, total: n, onIndex: go } = live.current;
      if (e.key === "Escape") go(null);
      else if (e.key === "ArrowLeft" && i > 0) go(i - 1);
      else if (e.key === "ArrowRight" && i < n - 1) go(i + 1);
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  const run = (promise: Promise<void>, what: string) => void promise.catch((err) => toast.error(what, { description: errorMessage(err) }));
  const playable = (m.kind === "video" || m.kind === "gif") && m.localUrl;
  const still = m.kind === "image" || m.kind === "sticker" ? (m.localUrl ?? m.thumbnail) : m.thumbnail;

  return (
    <motion.div
      className="fz-mviewer"
      role="dialog"
      aria-modal="true"
      aria-label={`Mídia ${index + 1} de ${total}`}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.14 }}
    >
      <div className="fz-mviewer-bar">
        <div className="flex min-w-0 items-center gap-3">
          <Avatar name={item.senderName} jid={item.key.fromMe ? "me" : item.senderName} size={40} />
          <div className="min-w-0">
            <div className="truncate text-[15px] text-fg">
              {item.senderName}
              {showChat && item.chatName && item.chatName !== item.senderName && <span className="text-muted"> · {item.chatName}</span>}
            </div>
            <div className="text-[13px] text-muted">
              {formatDayLabel(item.timestamp)} às {formatClock(item.timestamp)}
              {m.size != null && ` · ${formatBytes(m.size)}`}
            </div>
          </div>
        </div>
        <div className="flex items-center gap-1">
          <span className="mr-2 text-[13px] text-muted tabular-nums">
            {index + 1} de {total}
            {!done && "+"}
          </span>
          <Button variant="ghost" size="sm" icon={IconChats} onClick={() => (onIndex(null), onOpenMessage(item.key))}>
            Ir para a mensagem
          </Button>
          {m.localPath ? (
            <>
              <IconButton icon={IconExternal} label="Abrir no aplicativo padrão" size={40} onClick={() => run(backend.api.openPath(m.localPath!), "Não deu para abrir o arquivo")} />
              <IconButton icon={IconFolder} label="Mostrar na pasta" size={40} onClick={() => run(backend.api.revealPath(m.localPath!), "Não deu para mostrar o arquivo")} />
            </>
          ) : (
            <IconButton icon={IconDownload} label="Baixar" size={40} disabled={busy} onClick={() => onDownload(item.key)} />
          )}
          <IconButton icon={IconClose} label="Fechar (Esc)" size={40} onClick={() => onIndex(null)} />
        </div>
      </div>

      <div className="fz-mviewer-stage" onClick={(e) => e.target === e.currentTarget && onIndex(null)}>
        {playable ? (
          <video key={id} className="fz-mviewer-media" src={m.localUrl!} poster={m.thumbnail ?? undefined} controls={m.kind === "video"} autoPlay loop={m.kind === "gif"} muted={m.kind === "gif"} playsInline />
        ) : still ? (
          <img key={id} className="fz-mviewer-media" src={still} alt={m.caption ?? ""} draggable={false} decoding="async" style={m.localUrl || m.kind === "sticker" ? undefined : { filter: "blur(8px)" }} />
        ) : (
          <div className="text-muted">Sem prévia</div>
        )}
        {!m.localUrl && (
          <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
            {busy ? (
              <span className="fz-mviewer-round">
                <Spinner size={30} />
              </span>
            ) : m.kind === "video" ? (
              <button type="button" className="fz-mviewer-round pointer-events-auto" aria-label="Baixar e reproduzir" onClick={() => onDownload(item.key)}>
                <IconPlay size={30} />
              </button>
            ) : null}
          </div>
        )}
        {index > 0 && (
          <button type="button" className="fz-mviewer-nav left-4" aria-label="Anterior" title="Anterior (←)" onClick={() => onIndex(index - 1)}>
            <IconChevronLeft size={26} />
          </button>
        )}
        {index < total - 1 && (
          <button type="button" className="fz-mviewer-nav right-4" aria-label="Próxima" title="Próxima (→)" onClick={() => onIndex(index + 1)}>
            <IconChevronRight size={26} />
          </button>
        )}
      </div>
      {m.caption && <div className="fz-mviewer-caption selectable">{m.caption}</div>}
    </motion.div>
  );
}
