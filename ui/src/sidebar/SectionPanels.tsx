/**
 * Painéis das seções do trilho que a casca desenha sozinha: Arquivadas, Comunidades (ainda sem
 * suporte) e os substitutos de Status / Canais / Ligações enquanto os módulos deles não existem.
 */
import { useMemo } from "react";
import { IconArchive, IconCall, IconChannel, IconCommunities, IconPhoneDevice, IconStatus } from "@/icons";
import type { PanelProps } from "@/shell/optional";
import { useChats } from "@/stores/chats";
import { ChatList } from "./ChatList";
import { Empty, SkeletonList } from "./Empty";
import { PanelBody, PanelHeader } from "./PanelHeader";

export function ArchivedPanel() {
  const chats = useChats((s) => s.chats);
  const loaded = useChats((s) => s.loaded);
  const items = useMemo(() => chats.filter((c) => c.archived), [chats]);
  return (
    <>
      <PanelHeader title="Arquivadas" />
      <p className="shrink-0 px-6 pt-1 pb-4 text-[14px] leading-[1.45] text-muted">
        Essas conversas permanecem arquivadas quando você recebe novas mensagens. Para mudar essa configuração, abra o WhatsApp no celular e acesse{" "}
        <strong className="font-semibold text-fg">Configurações &gt; Conversas</strong>.
      </p>
      <div className="mx-6 h-px shrink-0 bg-divider" role="separator" />
      <div className="mt-2 flex min-h-0 flex-1 flex-col">
        {!loaded ? (
          <SkeletonList />
        ) : items.length === 0 ? (
          <Empty icon={IconArchive} title="Nenhuma conversa arquivada" text="Clique com o botão direito numa conversa › Arquivar conversa." />
        ) : (
          <ChatList items={items} label="Conversas arquivadas" showArchived={false} onEscape={() => undefined} />
        )}
      </div>
    </>
  );
}

/** Aviso honesto de recurso que o ferrozap ainda não tem. */
export function Unsupported({ title, icon: Icon, what }: { title: string; icon: typeof IconCommunities; what: string }) {
  return (
    <>
      <PanelHeader title={title} />
      <PanelBody>
        <div className="flex flex-col items-center px-10 pt-20 text-center">
          <span className="flex h-[72px] w-[72px] items-center justify-center rounded-full bg-surface text-muted">
            <Icon size={32} strokeWidth={1.5} />
          </span>
          <div className="mt-5 text-[17px] text-fg">{what}</div>
          <div className="mt-2 flex items-center gap-1.5 text-[14px] leading-relaxed text-muted">
            <IconPhoneDevice size={16} className="shrink-0" />
            Por enquanto, use o WhatsApp no celular.
          </div>
        </div>
      </PanelBody>
    </>
  );
}

export function CommunitiesPanel() {
  return <Unsupported title="Comunidades" icon={IconCommunities} what="O EmberZap ainda não mostra comunidades." />;
}

// TODO(status): some quando `ui/src/status/index.ts` exportar `StatusPanel`.
export function StatusFallback(_: PanelProps) {
  return <Unsupported title="Status" icon={IconStatus} what="Os status ainda não chegaram ao EmberZap." />;
}

// TODO(calls): some quando `ui/src/calls/index.ts` exportar `CallsPanel`.
export function CallsFallback(_: PanelProps) {
  return <Unsupported title="Ligações" icon={IconCall} what="O EmberZap ainda não faz nem recebe ligações." />;
}

// TODO(channels): some quando `ui/src/channels/index.ts` exportar `ChannelsPanel`. Até lá, lista os
// canais seguidos (que já vêm em `listChats` com `kind: "newsletter"`).
export function ChannelsFallback(_: PanelProps) {
  const chats = useChats((s) => s.chats);
  const items = useMemo(() => chats.filter((c) => c.kind === "newsletter"), [chats]);
  return (
    <>
      <PanelHeader title="Canais" />
      <div className="flex min-h-0 flex-1 flex-col">
        {items.length === 0 ? (
          <Empty icon={IconChannel} title="Você não segue nenhum canal" text="Os canais que você segue no celular aparecem aqui." />
        ) : (
          <ChatList items={items} label="Canais" showArchived={false} onEscape={() => undefined} />
        )}
      </div>
    </>
  );
}
