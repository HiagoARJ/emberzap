// Painel da conversa: cabeçalho, linha do tempo, compositor e o que flutua sobre eles.
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { IconAttach, IconLock } from "@/icons";
import type { Jid } from "@/lib/types";
import { AttachmentPreview } from "./AttachmentPreview";
import { attachFiles, attachPaths } from "./attachments";
import { backend } from "./backend";
import { ChatBackdrop, useChatBackground } from "./ChatBackdrop";
import { Composer } from "./Composer";
import { AlbumDialog } from "./Album";
import { MessageMenu } from "./ContextMenu";
import { Header } from "./Header";
import { PinnedBar } from "./PinnedBar";
import { ImageViewer, useViewer } from "./ImageViewer";
import { InfoPanel } from "./InfoPanel";
import { phoneFromJid } from "./labels";
import { SearchBar } from "./SearchBar";
import { SelectionBar } from "./SelectionBar";
import { handleAudioEvent, handleBackendEvent, openChat, useChatStore } from "./store";
import { Timeline } from "./Timeline";

export interface ChatViewProps {
  jid: Jid | null;
}

/** Ouve o backend enquanto o painel existe; os manipuladores leem a conversa aberta da loja. */
function useBackendEvents() {
  useEffect(() => {
    let alive = true;
    const offs: (() => void)[] = [];
    const keep = (p: Promise<() => void>) =>
      p.then(
        (off) => (alive ? offs.push(off) : off()),
        (e) => console.warn("emberzap: não deu para ouvir eventos", e),
      );
    void keep(backend.onBackendEvent((e) => handleBackendEvent(e)));
    void keep(backend.onAudioEvent((e) => handleAudioEvent(e)));
    void backend.api
      .audioState()
      .then((state) => alive && useChatStore.setState({ playback: state }))
      .catch(() => undefined);
    return () => {
      alive = false;
      for (const off of offs) off();
    };
  }, []);
}

export function ChatView({ jid }: ChatViewProps) {
  useBackendEvents();
  useEffect(() => {
    void openChat(jid);
    useViewer.setState({ id: null });
  }, [jid]);

  if (!jid) return <Placeholder />;
  return <Conversation key={jid} jid={jid} />;
}

/** Só monta depois que a loja já é desta conversa: senão a linha do tempo e o compositor
 *  veriam por um quadro as mensagens e o estado da conversa anterior. */
function Conversation({ jid }: { jid: Jid }) {
  const ready = useChatStore((s) => s.jid === jid);
  const background = useChatBackground(jid);
  if (!ready)
    return (
      <div className="fz-chat">
        <ChatBackdrop background={background} />
      </div>
    );
  return <OpenConversation jid={jid} />;
}

const hasFiles = (e: React.DragEvent) => Array.from(e.dataTransfer.types).includes("Files");

function OpenConversation({ jid }: { jid: Jid }) {
  const panel = useChatStore((s) => s.panel);
  const searchOpen = useChatStore((s) => s.searchOpen);
  const selecting = useChatStore((s) => s.selecting);
  const attachments = useChatStore((s) => s.attachments.length);
  const title = useChatStore((s) => s.chat?.displayName) || phoneFromJid(jid);
  const [dragging, setDragging] = useState(false);
  const depth = useRef(0);
  const root = useRef<HTMLDivElement>(null);
  const background = useChatBackground(jid);

  // No app, o Tauri entrega os arquivos arrastados como caminhos, por evento próprio.
  useEffect(() => {
    if (!backend.native) return;
    let off: (() => void) | null = null;
    let alive = true;
    const inside = (p: { x: number; y: number }) => {
      const r = root.current?.getBoundingClientRect();
      const x = p.x / window.devicePixelRatio;
      const y = p.y / window.devicePixelRatio;
      return !!r && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
    };
    void import("@tauri-apps/api/webview")
      .then(({ getCurrentWebview }) =>
        getCurrentWebview().onDragDropEvent((ev) => {
          const p = ev.payload;
          if (p.type === "enter" || p.type === "over") setDragging(inside(p.position));
          else if (p.type === "leave") setDragging(false);
          else if (p.type === "drop") {
            setDragging(false);
            if (inside(p.position) && p.paths.length) void attachPaths(p.paths);
          }
        }),
      )
      .then((unlisten) => (alive ? (off = unlisten) : unlisten()))
      .catch(() => undefined);
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  return (
    <div ref={root} className="fz-chat">
      <div className="flex min-w-0 flex-1 flex-col">
        <Header jid={jid} />
        <PinnedBar />
        {searchOpen && <SearchBar />}
        <div
          className="relative flex min-h-0 flex-1 flex-col"
          onDragEnter={(e) => {
            if (!hasFiles(e)) return;
            e.preventDefault();
            depth.current++;
            setDragging(true);
          }}
          onDragOver={(e) => {
            if (!hasFiles(e)) return;
            e.preventDefault();
            e.dataTransfer.dropEffect = "copy";
          }}
          onDragLeave={() => {
            depth.current = Math.max(0, depth.current - 1);
            if (!depth.current) setDragging(false);
          }}
          onDrop={(e) => {
            if (!hasFiles(e)) return;
            e.preventDefault();
            depth.current = 0;
            setDragging(false);
            void attachFiles(Array.from(e.dataTransfer.files));
          }}
        >
          {/* O fundo vai por trás da linha do tempo e do compositor: a pílula flutua sobre ele. */}
          <ChatBackdrop background={background} />
          <div className="relative min-h-0 flex-1">
            <Timeline />
          </div>
          {/* Selecionando, a barra de ações fica no lugar do compositor (que continua montado,
              guardando o rascunho). */}
          <div className={selecting ? "hidden" : "contents"}>
            <Composer jid={jid} />
          </div>
          {selecting && <SelectionBar />}
          <AnimatePresence>{attachments > 0 && <AttachmentPreview key="attach" jid={jid} title={title} />}</AnimatePresence>
          <AnimatePresence>
            {dragging && (
              <motion.div className="fz-drop" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.12 }}>
                <div className="fz-drop-inner">
                  <IconAttach size={40} />
                  <div className="mt-3 text-[18px] text-fg">Solte os arquivos para enviar</div>
                  <div className="mt-1 text-[14px] text-muted">para {title}</div>
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      </div>
      <AnimatePresence>{panel === "info" && <InfoPanel key="info" jid={jid} />}</AnimatePresence>
      <MessageMenu />
      <ImageViewer />
      <AlbumDialog />
    </div>
  );
}

function Placeholder() {
  return (
    <div className="fz-placeholder">
      <div className="fz-placeholder-art" aria-hidden>
        <svg viewBox="0 0 120 120" width="96" height="96">
          <circle cx="60" cy="60" r="56" fill="var(--surface)" />
          <path d="M38 44h44a8 8 0 0 1 8 8v20a8 8 0 0 1-8 8H58l-12 10v-10h-8a8 8 0 0 1-8-8V52a8 8 0 0 1 8-8z" fill="none" stroke="var(--accent)" strokeWidth="4" strokeLinejoin="round" />
          <circle cx="48" cy="62" r="3.5" fill="var(--accent)" />
          <circle cx="60" cy="62" r="3.5" fill="var(--accent)" />
          <circle cx="72" cy="62" r="3.5" fill="var(--accent)" />
        </svg>
      </div>
      <div className="mt-6 text-[28px] font-normal tracking-tight text-fg">EmberZap</div>
      <div className="mt-2 max-w-[420px] text-[14px] leading-[20px] text-muted">Selecione uma conversa para começar. Mensagens, mídias e áudios aparecem aqui, sem travar.</div>
      <div className="fz-placeholder-foot">
        <IconLock size={13} />
        Mensagens com criptografia de ponta a ponta
      </div>
    </div>
  );
}
