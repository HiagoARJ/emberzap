/**
 * "Listas" de conversas: criar, renomear e apagar (aberto pelo ▾ dos filtros ou pelo "Adicionar à
 * lista › Nova lista…" do menu de uma conversa, que já põe a conversa na lista criada).
 */
import { useEffect, useRef, useState } from "react";
import { Button, IconButton } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { IconCheck, IconDelete, IconEdit, IconLabel } from "@/icons";
import { api } from "@/lib/ipc";
import type { ChatList } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { reportError } from "@/stores/notify";
import { useUi } from "@/stores/ui";

const COLORS = ["#21c063", "#53bdeb", "#f2c14e", "#f15c6d", "#a77bdb", "#ff8a3d"];

function Row({ list }: { list: ChatList }) {
  const [editing, setEditing] = useState(false);
  const [name, setName] = useState(list.name);
  const [confirm, setConfirm] = useState(false);
  useEffect(() => setName(list.name), [list.name]);

  const save = async () => {
    const v = name.trim();
    if (!v || v === list.name) return setEditing(false);
    try {
      await api.renameChatList(list.id, v);
      await useChats.getState().reloadLists();
      setEditing(false);
    } catch (e) {
      reportError("chat_lists", e);
    }
  };
  const remove = async () => {
    try {
      await api.deleteChatList(list.id);
      await useChats.getState().reloadLists();
      useChats.getState().scheduleReload();
    } catch (e) {
      reportError("chat_lists", e);
    }
  };

  return (
    <div className="flex min-h-11 items-center gap-3 rounded-lg px-2 py-1 hover:bg-row-hover">
      <span className="h-3 w-3 shrink-0 rounded-full" style={{ background: list.color ?? "var(--text-muted)" }} />
      {editing ? (
        <input
          autoFocus
          value={name}
          maxLength={40}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void save();
            if (e.key === "Escape") {
              e.stopPropagation();
              setEditing(false);
              setName(list.name);
            }
          }}
          className="h-8 min-w-0 flex-1 border-b-2 border-accent bg-transparent text-[15px] text-fg outline-none"
        />
      ) : (
        <span className="min-w-0 flex-1 truncate text-[15px] text-fg">
          {list.name} <span className="text-[12.5px] text-muted">· {list.chatCount === 1 ? "1 conversa" : `${list.chatCount} conversas`}</span>
        </span>
      )}
      {confirm ? (
        <>
          <span className="text-[12.5px] text-muted">Apagar?</span>
          <Button size="sm" variant="danger" onClick={() => void remove()}>
            Apagar
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setConfirm(false)}>
            Não
          </Button>
        </>
      ) : editing ? (
        <IconButton icon={IconCheck} label="Salvar nome" size={32} onClick={() => void save()} className="text-accent" />
      ) : (
        <>
          <IconButton icon={IconEdit} label={`Renomear ${list.name}`} size={32} iconSize={17} onClick={() => setEditing(true)} />
          <IconButton icon={IconDelete} label={`Apagar ${list.name}`} size={32} iconSize={17} tone="danger" onClick={() => setConfirm(true)} />
        </>
      )}
    </div>
  );
}

export function ListsDialog() {
  const { open, create, addChat } = useUi((s) => s.listsDialog);
  const lists = useChats((s) => s.lists);
  const chatName = useChats((s) => (addChat ? s.byJid.get(addChat)?.displayName : null));
  const [name, setName] = useState("");
  const [color, setColor] = useState(COLORS[0]!);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const close = () => useUi.getState().closeListsDialog();

  useEffect(() => {
    if (!open) return;
    setName("");
    void useChats.getState().reloadLists();
    if (create) setTimeout(() => input.current?.focus(), 60);
  }, [open, create]);

  const add = async () => {
    const v = name.trim();
    if (!v) return;
    setBusy(true);
    try {
      const list = await api.createChatList(v, color);
      if (addChat) await api.setChatInList(addChat, list.id, true);
      await useChats.getState().reloadLists();
      useChats.getState().scheduleReload();
      setName("");
      if (addChat) close();
    } catch (e) {
      reportError("chat_lists", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={close}
      icon={IconLabel}
      title="Listas"
      description={addChat ? `Crie uma lista para ${chatName ?? "esta conversa"}.` : "Agrupe conversas para filtrar a lista pelo ▾."}
      width={460}
    >
      <div className="flex items-center gap-2">
        <input
          ref={input}
          value={name}
          maxLength={40}
          placeholder="Nome da nova lista"
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => e.key === "Enter" && void add()}
          className="h-10 min-w-0 flex-1 rounded-lg border border-chip-border bg-surface px-3 text-[15px] text-fg outline-none placeholder:text-muted focus:border-accent"
        />
        <Button variant="primary" loading={busy} disabled={!name.trim()} onClick={() => void add()}>
          Criar
        </Button>
      </div>
      <div role="radiogroup" aria-label="Cor da lista" className="mt-2.5 flex gap-2">
        {COLORS.map((c) => (
          <button
            key={c}
            type="button"
            role="radio"
            aria-checked={color === c}
            aria-label={`Cor ${c}`}
            onClick={() => setColor(c)}
            className="fz-color h-6 w-6 rounded-full"
            style={{ background: c, outline: color === c ? "2px solid var(--text)" : undefined, outlineOffset: 2 }}
          />
        ))}
      </div>
      {!addChat && (
        <div className="mt-4">
          {lists.length === 0 ? (
            <div className="py-4 text-center text-[13.5px] text-muted">Nenhuma lista ainda.</div>
          ) : (
            lists.map((l) => <Row key={l.id} list={l} />)
          )}
        </div>
      )}
    </Modal>
  );
}
