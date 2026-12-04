/**
 * Tela principal no modelo do WhatsApp Desktop:
 *
 *   ┌ barra de título ─────────────────────────────────────────────┐
 *   │ trilho │╭ painel da esquerda (seção) ─┬─ conversa / tela vazia ┤
 *   │        ││                             │                        │
 *
 * A moldura (barra + trilho + área vazia) é `--chrome`; o painel da esquerda é um cartão
 * (`--panel`) com borda fina e canto arredondado no alto à esquerda. A galeria "Mídia" cobre o
 * painel e a conversa.
 */
import { memo, useCallback, useEffect, useState, type ComponentType } from "react";
import { ChatView } from "@/chat";
import { jumpTo as chatJumpTo, useChatStore } from "@/chat/store";
import type { Jid, MessageKey } from "@/lib/types";
import { ProfilePanel, SettingsPanel } from "@/settings/SettingsPanel";
import { ArchivedPanel, CallsFallback, ChannelsFallback, CommunitiesPanel, StatusFallback } from "@/sidebar/SectionPanels";
import { Sidebar } from "@/sidebar/Sidebar";
import { useSidebarWidth } from "@/sidebar/useSidebarWidth";
import { useChats } from "@/stores/chats";
import { useUi, type RailSection } from "@/stores/ui";
import { EmptyMain } from "./EmptyMain";
import {
  lazyCallsHome,
  lazyCallsPanel,
  lazyChannelsPanel,
  lazyMediaGallery,
  lazyStatusPanel,
  Optional,
  PendingPanel,
  type MediaGalleryProps,
  type PanelProps,
} from "./optional";
import { Rail } from "./Rail";
import { IconMedia } from "@/icons";

const StatusPanelLazy = lazyStatusPanel(StatusFallback);
// Os sobrepostos de status ficam na raiz do App (`StatusOverlays`), não presos ao painel.
const StatusPanel = (p: PanelProps) => <StatusPanelLazy {...p} mountOverlays={false} />;
const ChannelsPanel = lazyChannelsPanel(ChannelsFallback);
const CallsPanel = lazyCallsPanel(CallsFallback);
const CallsHome = lazyCallsHome(() => <EmptyMain />);

// TODO(media): some quando `ui/src/media/index.ts` exportar `MediaGallery`.
function MediaFallback({ onClose }: MediaGalleryProps) {
  return (
    <div className="flex h-full flex-col bg-panel">
      <div className="flex h-16 items-center px-5">
        <h1 className="flex-1 text-[22px] font-medium text-fg">Mídia</h1>
        <button type="button" onClick={onClose} className="rounded-full px-4 py-1.5 text-[14px] text-accent hover:bg-row-hover">
          Fechar
        </button>
      </div>
      <PendingPanel icon={IconMedia} title="Galeria em construção" text="Fotos, vídeos, documentos e links de todas as conversas vão aparecer aqui." />
    </div>
  );
}
const MediaGallery = lazyMediaGallery(MediaFallback);

const openChat = (jid: Jid) => useUi.getState().openChat(jid);

/** Rola até a mensagem quando a conversa dela terminar de abrir (pedido da galeria). */
export function openMessage(key: MessageKey) {
  const ui = useUi.getState();
  ui.setMediaOpen(false);
  if (ui.section !== "chats" && ui.section !== "archived") ui.setSection("chats");
  ui.openChat(key.chat);
  const ready = (s: ReturnType<typeof useChatStore.getState>) => s.jid === key.chat && !s.loading;
  const go = () => void chatJumpTo(key.id).catch(() => undefined);
  if (ready(useChatStore.getState())) return go();
  const off = useChatStore.subscribe((s) => {
    if (!ready(s)) return;
    off();
    clearTimeout(t);
    // Um quadro para a linha do tempo montar antes de rolar.
    requestAnimationFrame(go);
  });
  const t = setTimeout(off, 8000);
}

const PANELS: Record<RailSection, ComponentType<PanelProps>> = {
  chats: Sidebar,
  archived: ArchivedPanel,
  calls: CallsPanel,
  status: StatusPanel,
  channels: ChannelsPanel,
  communities: CommunitiesPanel,
  settings: SettingsPanel,
  profile: ProfilePanel,
};

const LeftPanel = memo(function LeftPanel() {
  const section = useUi((s) => s.section);
  const { width, handleProps } = useSidebarWidth();
  const Panel = PANELS[section];
  return (
    <aside className="relative flex h-full shrink-0 flex-col border-r border-shell-border bg-panel" style={{ width }} aria-label="Painel">
      <Optional>
        <Panel onOpenChat={openChat} />
      </Optional>
      <div className="fz-resizer" {...handleProps} />
    </aside>
  );
});

const Right = memo(function Right() {
  const activeJid = useUi((s) => s.activeJid);
  const calls = useUi((s) => s.section === "calls");
  return (
    <main className="relative min-w-0 flex-1 overflow-hidden">
      {/* A conversa fica sempre montada (ouve o backend); sem conversa, a tela vazia cobre. */}
      <div className={activeJid ? "absolute inset-0 bg-chat" : "absolute inset-0 invisible"} aria-hidden={!activeJid}>
        <ChatView jid={activeJid} />
      </div>
      {!activeJid && (
        <div className="absolute inset-0">
          {calls ? (
            <Optional>
              <CallsHome onOpenChat={openChat} />
            </Optional>
          ) : (
            <EmptyMain />
          )}
        </div>
      )}
    </main>
  );
});

function MediaLayer() {
  const open = useUi((s) => s.mediaOpen);
  const chat = useUi((s) => s.mediaChat);
  const chatName = useChats((s) => (chat ? s.byJid.get(chat)?.displayName : undefined));
  // Monta na primeira abertura e fica (a galeria guarda a rolagem entre aberturas).
  const [mounted, setMounted] = useState(open);
  useEffect(() => {
    if (open) setMounted(true);
  }, [open]);
  const close = useCallback(() => useUi.getState().setMediaOpen(false), []);
  if (!mounted) return null;
  return (
    <div className={open ? "absolute inset-0 z-20 bg-panel" : "hidden"}>
      <Optional>
        <MediaGallery key={chat ?? "all"} onClose={close} chat={chat} chatName={chatName} onOpenMessage={openMessage} />
      </Optional>
    </div>
  );
}

export function Shell() {
  return (
    <>
      <Rail />
      <div className="relative flex min-w-0 flex-1 overflow-hidden rounded-tl-[8px] border-t border-l border-shell-border">
        <LeftPanel />
        <Right />
        <MediaLayer />
      </div>
    </>
  );
}
