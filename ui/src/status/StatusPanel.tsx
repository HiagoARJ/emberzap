/**
 * Painel esquerdo "Status": Meu status, Recente, Vistos e Silenciados (recolhível).
 *
 *   <StatusPanel onOpenChat={(jid) => …} />
 *   <StatusPanel onOpenChat={…} mountOverlays={false} />   // se a casca montar <StatusOverlays/> por conta própria
 *
 * Por padrão monta, em portal, o visualizador e os editores (`StatusOverlays`), que somem junto
 * com o painel. Liga os eventos `statusChanged` enquanto estiver montado.
 */
import { memo, useEffect, useRef, useState } from "react";
import { Avatar } from "@/components/Avatar";
import { IconButton } from "@/components/Button";
import { Menu, type MenuEntry } from "@/components/Menu";
import { Spinner } from "@/components/Spinner";
import { IconAdd, IconChats, IconChevronDown, IconEdit, IconLock, IconMedia, IconMenu, IconMuted, IconRefresh, IconStatus, IconUnmuted } from "@/icons";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/ipc";
import type { Jid, StatusContact } from "@/lib/types";
import { useUi } from "@/stores/ui";
import { toast } from "sonner";
import { section } from "./backend";
import { StatusComposer } from "./Composer";
import { formatStatusTime } from "./format";
import { StatusRing } from "./StatusRing";
import { StatusViewer } from "./StatusViewer";
import { openMediaComposer, openMyStatus, openSavedStatusViewer, openStatusViewer, openTextComposer, useStatusFeed } from "./store";
import "./status.css";

export interface StatusPanelProps {
  onOpenChat: (jid: Jid) => void;
  /** `false` quando a casca monta `<StatusOverlays>` sozinha (padrão: o painel monta). */
  mountOverlays?: boolean;
}

/** Visualizador + editores de publicação. */
export function StatusOverlays({ onOpenChat }: { onOpenChat: (jid: Jid) => void }) {
  return (
    <>
      <StatusViewer onOpenChat={onOpenChat} />
      <StatusComposer />
    </>
  );
}

/** Minuto atual, para "Hoje às"/"Ontem às" virarem sem recarregar. */
function useMinute(): number {
  const [m, setM] = useState(() => Math.floor(Date.now() / 60_000));
  useEffect(() => {
    const t = setInterval(() => setM(Math.floor(Date.now() / 60_000)), 30_000);
    return () => clearInterval(t);
  }, []);
  return m;
}

export function StatusPanel({ onOpenChat, mountOverlays = true }: StatusPanelProps) {
  const feed = useStatusFeed((s) => s.feed);
  const loaded = useStatusFeed((s) => s.loaded);
  const error = useStatusFeed((s) => s.error);
  const profile = useStatusFeed((s) => s.profile);
  const minute = useMinute();
  const [addAnchor, setAddAnchor] = useState<HTMLElement | null>(null);
  const [moreAnchor, setMoreAnchor] = useState<HTMLElement | null>(null);
  const [rowMenu, setRowMenu] = useState<{ contact: StatusContact; at: { x: number; y: number } } | null>(null);
  const [mutedOpen, setMutedOpen] = useState(false);
  const [tab, setTab] = useState<"recent" | "saved">("recent");
  const [saved, setSaved] = useState<StatusContact[] | null>(null);
  const [savedError, setSavedError] = useState<string | null>(null);
  const addRef = useRef<HTMLButtonElement>(null);
  const mutedRef = useRef<HTMLDivElement>(null);

  useEffect(() => useStatusFeed.getState().start(), []);

  // "Salvos": relê ao abrir a aba e sempre que o feed muda (status novo, apagado…).
  useEffect(() => {
    if (tab !== "saved") return;
    let alive = true;
    section()
      .api.listSavedStatuses()
      .then((list) => {
        if (!alive) return;
        setSaved(list);
        setSavedError(null);
      })
      .catch((e) => alive && setSavedError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [tab, feed]);

  const now = new Date(minute * 60_000);
  const mine = feed.mine;
  const lastMine = mine[mine.length - 1];

  const addItems: MenuEntry[] = [
    { label: "Texto", icon: IconEdit, onSelect: openTextComposer },
    { label: "Foto ou vídeo", icon: IconMedia, onSelect: () => void openMediaComposer() },
  ];
  const moreItems: MenuEntry[] = [
    { label: "Privacidade do status", icon: IconLock, onSelect: () => useUi.getState().openSettings("privacidade") },
    {
      label: "Status silenciados",
      icon: IconMuted,
      disabled: feed.muted.length === 0,
      note: feed.muted.length === 0 ? "nenhum" : undefined,
      onSelect: () => {
        setMutedOpen(true);
        setTimeout(() => mutedRef.current?.scrollIntoView({ block: "start", behavior: "smooth" }), 30);
      },
    },
  ];

  const toggleMute = async (c: StatusContact) => {
    try {
      await section().api.muteStatus(c.jid, !c.muted);
      useStatusFeed.getState().scheduleReload();
    } catch (e) {
      toast.error("Não foi possível alterar", { description: errorMessage(e) });
    }
  };

  const openRow = (c: StatusContact) => openStatusViewer(c.jid);
  const onMenu = (c: StatusContact, at: { x: number; y: number }) => setRowMenu({ contact: c, at });
  const empty = loaded && !error && feed.recent.length + feed.viewed.length + feed.muted.length === 0;

  return (
    <section className="flex h-full w-full min-w-0 flex-col" aria-label="Status">
      <header className="flex h-[60px] shrink-0 items-center gap-1 pr-3 pl-5">
        <h1 className="min-w-0 flex-1 truncate text-[22px] font-semibold text-fg">Status</h1>
        <IconButton ref={addRef} icon={IconAdd} label="Adicionar status" active={!!addAnchor} aria-haspopup="menu" onClick={(e) => setAddAnchor(addAnchor ? null : e.currentTarget)} size={38} />
        <IconButton icon={IconMenu} label="Mais opções" active={!!moreAnchor} aria-haspopup="menu" onClick={(e) => setMoreAnchor(moreAnchor ? null : e.currentTarget)} size={38} />
      </header>

      <div className="flex shrink-0 gap-2 px-5 pb-2" role="tablist" aria-label="Status">
        {(
          [
            ["recent", "Recentes"],
            ["saved", "Salvos"],
          ] as const
        ).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            onClick={() => setTab(id)}
            className={cn(
              "h-8 rounded-full px-3.5 text-[14px] transition-colors",
              tab === id ? "bg-accent-soft font-medium text-accent" : "border border-divider text-muted hover:bg-surface-hover hover:text-fg",
            )}
          >
            {label}
          </button>
        ))}
      </div>

      {tab === "saved" ? (
        <div className="min-h-0 flex-1 overflow-y-auto pb-4">
          <p className="mx-5 mb-2 text-[13px] leading-snug text-muted">
            Todos os status que chegaram ao EmberZap ficam guardados aqui, inclusive depois das 24 horas. Ficam só neste computador.
          </p>
          {savedError ? (
            <div className="mx-5 mt-6 text-center text-[14px] text-muted">Não foi possível carregar os status salvos. {savedError}</div>
          ) : !saved ? (
            <div className="flex justify-center py-10 text-muted">
              <Spinner size={22} label="Carregando status salvos" />
            </div>
          ) : saved.length === 0 ? (
            <div className="mx-6 mt-10 flex flex-col items-center gap-3 text-center text-muted">
              <IconStatus size={40} strokeWidth={1.3} />
              <span className="text-[14px]">Nenhum status guardado ainda.</span>
            </div>
          ) : (
            <List
              title={`${saved.reduce((n, c) => n + c.items.length, 0)} status de ${saved.length} ${saved.length === 1 ? "pessoa" : "pessoas"}`}
              contacts={saved}
              minute={minute}
              onOpen={(c) => openSavedStatusViewer(saved, c.jid, c.items.length - 1)}
              onMenu={onMenu}
            />
          )}
        </div>
      ) : (
      <div className="min-h-0 flex-1 overflow-y-auto pb-4">
        <div
          role="button"
          tabIndex={0}
          onClick={() => (mine.length ? openMyStatus() : setAddAnchor(addRef.current))}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              if (mine.length) openMyStatus();
              else setAddAnchor(addRef.current);
            }
          }}
          className="mx-2 flex h-[72px] cursor-pointer items-center gap-3.5 rounded-xl px-3 transition-colors hover:bg-surface-hover"
        >
          <span className="relative shrink-0">
            <StatusRing viewed={mine.map(() => false)} size={54}>
              <Avatar jid={profile?.jid ?? "me"} name={profile?.pushName ?? "Você"} url={profile?.avatarUrl} size={mine.length ? 46 : 50} />
            </StatusRing>
            <button
              type="button"
              aria-label="Adicionar status"
              title="Adicionar status"
              onClick={(e) => {
                e.stopPropagation();
                setAddAnchor(addRef.current);
              }}
              className="absolute -right-0.5 -bottom-0.5 flex h-[22px] w-[22px] items-center justify-center rounded-full border-2 border-panel bg-accent text-on-accent"
            >
              <IconAdd size={14} strokeWidth={2.6} />
            </button>
          </span>
          <div className="min-w-0 flex-1">
            <div className="truncate text-[16px] text-fg">Meu status</div>
            <div className="truncate text-[13.5px] text-muted">{lastMine ? formatStatusTime(lastMine.timestamp, now) : "Clique para atualizar seu status"}</div>
          </div>
        </div>

        {!loaded ? (
          <div className="flex justify-center py-10 text-muted">
            <Spinner size={22} label="Carregando status" />
          </div>
        ) : error ? (
          <div className="mx-5 mt-6 flex flex-col items-center gap-3 text-center text-[14px] text-muted">
            <span>Não foi possível carregar os status.</span>
            <span className="text-[12.5px]">{error}</span>
            <button type="button" className="fz-ch-outline mt-1 inline-flex h-9 items-center gap-2 rounded-full px-4 text-[14px]" onClick={() => void useStatusFeed.getState().reload()}>
              <IconRefresh size={16} /> Tentar de novo
            </button>
          </div>
        ) : empty ? (
          <div className="mx-6 mt-10 flex flex-col items-center gap-3 text-center text-muted">
            <IconStatus size={40} strokeWidth={1.3} />
            <span className="text-[14px]">Nenhuma atualização dos seus contatos por enquanto.</span>
          </div>
        ) : (
          <>
            <List title="Recente" contacts={feed.recent} minute={minute} onOpen={openRow} onMenu={onMenu} />
            <List title="Vistos" contacts={feed.viewed} minute={minute} onOpen={openRow} onMenu={onMenu} />
            {feed.muted.length > 0 && (
              <div ref={mutedRef}>
                <button
                  type="button"
                  aria-expanded={mutedOpen}
                  onClick={() => setMutedOpen((v) => !v)}
                  className="mt-3 flex w-full items-center gap-2 px-5 py-2 text-left text-[12.5px] font-medium tracking-wide text-muted uppercase hover:text-fg"
                >
                  <span className="flex-1">Silenciados ({feed.muted.length})</span>
                  <IconChevronDown size={18} className={cn("transition-transform", mutedOpen && "rotate-180")} />
                </button>
                {mutedOpen && (
                  <div className="fz-st-muted-row">
                    {feed.muted.map((c) => (
                      <ContactRow key={c.jid} contact={c} minute={minute} dim onOpen={openRow} onMenu={onMenu} />
                    ))}
                  </div>
                )}
              </div>
            )}
          </>
        )}

        <div className="mx-6 mt-6 flex items-center justify-center gap-1.5 text-center text-[12.5px] text-muted">
          <IconLock size={13} />
          <span>Suas atualizações de status são protegidas com a criptografia de ponta a ponta</span>
        </div>
      </div>
      )}

      <Menu open={!!addAnchor} anchor={addAnchor} onClose={() => setAddAnchor(null)} items={addItems} label="Adicionar status" width={210} />
      <Menu open={!!moreAnchor} anchor={moreAnchor} onClose={() => setMoreAnchor(null)} items={moreItems} label="Mais opções" width={240} />
      <Menu
        open={!!rowMenu}
        at={rowMenu?.at}
        onClose={() => setRowMenu(null)}
        label="Opções do contato"
        width={240}
        items={
          rowMenu
            ? [
                { label: "Ver status", icon: IconStatus, onSelect: () => openRow(rowMenu.contact) },
                {
                  label: rowMenu.contact.muted ? "Reativar" : "Silenciar",
                  icon: rowMenu.contact.muted ? IconUnmuted : IconMuted,
                  onSelect: () => void toggleMute(rowMenu.contact),
                },
                { label: "Ir para a conversa", icon: IconChats, onSelect: () => onOpenChat(rowMenu.contact.jid) },
              ]
            : []
        }
      />
      {mountOverlays && <StatusOverlays onOpenChat={onOpenChat} />}
    </section>
  );
}

function List({
  title,
  contacts,
  minute,
  onOpen,
  onMenu,
}: {
  title: string;
  contacts: StatusContact[];
  minute: number;
  onOpen: (c: StatusContact) => void;
  onMenu: (c: StatusContact, at: { x: number; y: number }) => void;
}) {
  if (!contacts.length) return null;
  return (
    <div role="list" aria-label={title}>
      <div className="mt-3 px-5 py-2 text-[12.5px] font-medium tracking-wide text-muted uppercase">{title}</div>
      {contacts.map((c) => (
        <ContactRow key={c.jid} contact={c} minute={minute} onOpen={onOpen} onMenu={onMenu} />
      ))}
    </div>
  );
}

const ContactRow = memo(function ContactRow({
  contact,
  minute,
  dim,
  onOpen,
  onMenu,
}: {
  contact: StatusContact;
  minute: number;
  dim?: boolean;
  onOpen: (c: StatusContact) => void;
  onMenu: (c: StatusContact, at: { x: number; y: number }) => void;
}) {
  const last = contact.items[contact.items.length - 1];
  return (
    <div
      role="listitem"
      tabIndex={0}
      aria-label={`${contact.displayName}, ${contact.items.length} ${contact.items.length === 1 ? "atualização" : "atualizações"}`}
      onClick={() => onOpen(contact)}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onOpen(contact);
        }
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onMenu(contact, { x: e.clientX, y: e.clientY });
      }}
      className="mx-2 flex h-[72px] cursor-pointer items-center gap-3.5 rounded-xl px-3 transition-colors outline-none hover:bg-surface-hover focus-visible:bg-surface-hover"
    >
      <StatusRing viewed={contact.items.map((i) => i.viewed)} dim={dim} size={54}>
        <Avatar jid={contact.jid} name={contact.displayName} url={contact.avatarUrl} size={46} />
      </StatusRing>
      <div className="min-w-0 flex-1">
        <div className="truncate text-[16px] text-fg">{contact.displayName}</div>
        <div className="truncate text-[13.5px] text-muted">{last ? formatStatusTime(last.timestamp, new Date(minute * 60_000)) : ""}</div>
      </div>
    </div>
  );
});
