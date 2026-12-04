// Menu ⋮ do cabeçalho da conversa, com as opções do WhatsApp Desktop (na mesma ordem) e os
// diálogos delas: silenciar, mensagens temporárias, listas, exportar, denunciar, bloquear.
// Submenus ("Silenciar notificações ›", "Adicionar à lista ›") reabrem o menu no mesmo lugar.
import { useEffect, useState } from "react";
import { toast } from "sonner";
import {
  IconAdd,
  IconBlocked,
  IconCall,
  IconCheck,
  IconClearChat,
  IconClose,
  IconDelete,
  IconDisappearing,
  IconEvent,
  IconInfo,
  IconLabel,
  IconLeaveGroup,
  IconLink,
  IconMuted,
  IconSearch,
  IconSelect,
  IconUnmuted,
  IconUpload,
  IconWallpaper,
  IconWarning,
  type IconComponent,
} from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { ChatList, ExportFormat, Jid } from "@/lib/types";
import { useUi } from "@/stores/ui";
import { backend } from "./backend";
import { bareJid, setPanel, setSearchOpen, startSelecting, useChatStore } from "./store";
import { Button, ConfirmModal, Menu, Modal, Segmented, TextField, type MenuEntry } from "@/components";
import { cx } from "./ui";

type Page = "main" | "mute" | "lists";
type Dialog = "disappearing" | "export" | "report" | "block" | "newList" | null;

const HOUR = 3600;
const UNAVAILABLE = "Ainda não disponível no EmberZap";

const fail = (what: string) => (e: unknown) => toast.error(what, { description: errorMessage(e) });

export function ChatMenu({ jid, anchor, open, onClose }: { jid: Jid; anchor: HTMLElement | null; open: boolean; onClose: () => void }) {
  const chat = useChatStore((s) => s.chat);
  const [page, setPage] = useState<Page | null>(null);
  const [dialog, setDialog] = useState<Dialog>(null);
  const [lists, setLists] = useState<ChatList[] | null>(null);
  const [inLists, setInLists] = useState<string[]>([]);
  const [blocked, setBlocked] = useState<boolean | null>(null);

  const kind = chat?.kind ?? (jid.endsWith("@g.us") ? "group" : "direct");
  const group = kind === "group";
  const name = chat?.displayName || jid.split("@")[0]!;
  const muted = chat?.mutedUntil != null && chat.mutedUntil * 1000 > Date.now();

  useEffect(() => {
    if (open) setPage("main");
  }, [open]);
  useEffect(() => setInLists(chat?.lists ?? []), [chat?.lists]);

  // Bloqueio só se descobre pela lista de bloqueados: busca quando o menu abre.
  useEffect(() => {
    if (!open || group) return;
    let alive = true;
    backend.api
      .getBlocklist()
      .then((list) => alive && setBlocked((list ?? []).some((c) => bareJid(c.jid) === bareJid(jid))))
      .catch(() => alive && setBlocked(false));
    return () => {
      alive = false;
    };
  }, [open, group, jid]);

  const close = () => {
    setPage(null);
    onClose();
  };
  const goto = (p: Page) => () => setPage(p);
  const ask = (d: Dialog) => () => setDialog(d);

  const openLists = () => {
    setPage("lists");
    backend.api
      .listChatLists()
      .then((l) => setLists(l ?? []))
      .catch((e) => {
        setLists([]);
        fail("Não deu para carregar as listas")(e);
      });
  };

  const mute = (until: number | null) => backend.api.setMuted(jid, until).catch(fail("Não deu para mudar as notificações"));
  const toggleList = (id: string) => {
    const has = inLists.includes(id);
    setInLists(has ? inLists.filter((x) => x !== id) : [...inLists, id]);
    backend.api.setChatInList(jid, id, !has).catch((e) => {
      setInLists(inLists);
      fail("Não deu para mudar a lista")(e);
    });
  };

  const soon = (label: string, icon: IconComponent): MenuEntry => ({
    label: <span title={UNAVAILABLE}>{label}</span>,
    icon,
    disabled: true,
    note: "em breve",
    onSelect: () => undefined,
  });

  const main: MenuEntry[] = [
    { label: group ? "Dados do grupo" : "Dados do contato", icon: IconInfo, onSelect: () => setPanel("info") },
    { label: "Pesquisar", icon: IconSearch, onSelect: () => setSearchOpen(true) },
    { label: "Selecionar mensagens", icon: IconSelect, onSelect: () => startSelecting() },
    muted
      ? { label: "Ativar notificações", icon: IconUnmuted, onSelect: () => void mute(null) }
      : { label: "Silenciar notificações", icon: IconMuted, hint: "›", onSelect: goto("mute") },
    { label: "Mensagens temporárias", icon: IconDisappearing, onSelect: ask("disappearing") },
    { label: "Tema da conversa", icon: IconWallpaper, onSelect: () => useUi.getState().setWallpaperJid(jid) },
    { label: "Adicionar à lista", icon: IconLabel, hint: "›", onSelect: openLists },
    { label: "Exportar conversa", icon: IconUpload, onSelect: ask("export") },
    { label: "Fechar conversa", icon: IconClose, onSelect: () => useUi.getState().closeChat() },
    "sep",
    soon("Enviar link de ligação", IconLink),
    soon("Programar ligação", IconEvent),
    soon("Nova ligação em grupo", IconCall),
    "sep",
    { label: "Denunciar", icon: IconWarning, danger: true, onSelect: ask("report") },
    group
      ? { label: <span title={UNAVAILABLE}>Sair do grupo</span>, icon: IconLeaveGroup, danger: true, disabled: true, note: "em breve", onSelect: () => undefined }
      : { label: blocked ? "Desbloquear" : "Bloquear", icon: IconBlocked, danger: !blocked, disabled: blocked === null, onSelect: ask("block") },
    { label: "Limpar conversa", icon: IconClearChat, danger: true, onSelect: () => useUi.getState().setConfirm({ kind: "clear", jid }) },
    { label: "Apagar conversa", icon: IconDelete, danger: true, onSelect: () => useUi.getState().setConfirm({ kind: "delete", jid }) },
  ];

  const now = () => Math.floor(Date.now() / 1000);
  const mutePage: MenuEntry[] = [
    { section: "Silenciar por" },
    { label: "8 horas", onSelect: () => void mute(now() + 8 * HOUR) },
    { label: "1 semana", onSelect: () => void mute(now() + 7 * 24 * HOUR) },
    { label: "Sempre", onSelect: () => void mute(Number.MAX_SAFE_INTEGER) },
  ];

  const listsPage: MenuEntry[] = [
    { section: "Adicionar à lista" },
    ...(lists === null
      ? [{ label: "Carregando…", disabled: true, onSelect: () => undefined } as MenuEntry]
      : lists.map((l): MenuEntry => ({ label: l.name, checked: inLists.includes(l.id), onSelect: () => toggleList(l.id) }))),
    "sep",
    { label: "Nova lista…", icon: IconAdd, onSelect: ask("newList") },
  ];

  return (
    <>
      <Menu
        open={open && page !== null}
        onClose={close}
        anchor={anchor}
        align="end"
        width={page === "main" ? 268 : 232}
        label={page === "mute" ? "Silenciar notificações" : page === "lists" ? "Adicionar à lista" : "Opções da conversa"}
        items={page === "mute" ? mutePage : page === "lists" ? listsPage : main}
      />
      <DisappearingDialog open={dialog === "disappearing"} jid={jid} current={chat?.disappearingSecs ?? null} onClose={() => setDialog(null)} />
      <ExportDialog open={dialog === "export"} jid={jid} name={name} onClose={() => setDialog(null)} />
      <ReportDialog open={dialog === "report"} jid={jid} name={name} group={group} onClose={() => setDialog(null)} onBlocked={() => setBlocked(true)} />
      <ConfirmModal
        open={dialog === "block"}
        onClose={() => setDialog(null)}
        onConfirm={() => {
          setDialog(null);
          const p = blocked ? backend.api.unblock(jid) : backend.api.block(jid);
          p.then(() => {
            setBlocked(!blocked);
            toast.success(blocked ? `${name} foi desbloqueado` : `${name} foi bloqueado`);
          }).catch(fail(blocked ? "Não deu para desbloquear" : "Não deu para bloquear"));
        }}
        icon={IconBlocked}
        danger={!blocked}
        title={blocked ? `Desbloquear ${name}?` : `Bloquear ${name}?`}
        description={blocked ? "Vocês voltam a poder trocar mensagens e ligações." : "Contatos bloqueados não podem ligar nem mandar mensagens para você. Ele não é avisado."}
        confirmLabel={blocked ? "Desbloquear" : "Bloquear"}
      />
      <NewListDialog
        open={dialog === "newList"}
        onClose={() => setDialog(null)}
        onCreated={(l) => {
          setLists((x) => [...(x ?? []), l]);
          toggleList(l.id);
        }}
      />
    </>
  );
}

const DISAPPEARING: { secs: number | null; label: string }[] = [
  { secs: 24 * HOUR, label: "24 horas" },
  { secs: 7 * 24 * HOUR, label: "7 dias" },
  { secs: 90 * 24 * HOUR, label: "90 dias" },
  { secs: null, label: "Desativadas" },
];

function DisappearingDialog({ open, jid, current, onClose }: { open: boolean; jid: Jid; current: number | null; onClose: () => void }) {
  const [value, setValue] = useState<number | null>(current);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) setValue(current);
  }, [open, current]);
  const save = async () => {
    setBusy(true);
    try {
      await backend.api.setChatDisappearing(jid, value);
      toast.success(value ? `Mensagens temporárias: ${DISAPPEARING.find((d) => d.secs === value)?.label}` : "Mensagens temporárias desativadas");
      onClose();
    } catch (e) {
      fail("Não deu para mudar as mensagens temporárias")(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open={open}
      onClose={onClose}
      icon={IconDisappearing}
      title="Mensagens temporárias"
      description="Novas mensagens desta conversa somem depois do prazo escolhido. Vale para todos na conversa."
      width={420}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancelar
          </Button>
          <Button variant="primary" loading={busy} disabled={value === current} onClick={() => void save()}>
            Salvar
          </Button>
        </>
      }
    >
      <div role="radiogroup" aria-label="Prazo" className="flex flex-col">
        {DISAPPEARING.map((d) => (
          <button
            key={d.label}
            type="button"
            role="radio"
            aria-checked={value === d.secs}
            onClick={() => setValue(d.secs)}
            className="flex items-center gap-3 rounded-lg px-2 py-2.5 text-left text-[15px] text-fg hover:bg-surface-hover"
          >
            <span className={cx("fz-radio", value === d.secs && "is-on")} aria-hidden />
            {d.label}
          </button>
        ))}
      </div>
    </Modal>
  );
}

function ExportDialog({ open, jid, name, onClose }: { open: boolean; jid: Jid; name: string; onClose: () => void }) {
  const [media, setMedia] = useState<"no" | "yes">("no");
  const [format, setFormat] = useState<ExportFormat>("txt");
  const [busy, setBusy] = useState(false);
  const run = async () => {
    const file = `Conversa do WhatsApp com ${name.replace(/[\\/:*?"<>|]/g, "")}.${format}`;
    let path: string | null;
    if (backend.native) {
      const { save } = await import("@tauri-apps/plugin-dialog");
      path = await save({ title: "Exportar conversa", defaultPath: file, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    } else {
      path = `C:\\Users\\voce\\Downloads\\${file}`;
    }
    if (!path) return;
    setBusy(true);
    try {
      const final = await backend.api.exportChat(jid, format, path, media === "yes");
      onClose();
      const where = final || path;
      toast.success("Conversa exportada", { description: where, action: { label: "Mostrar na pasta", onClick: () => void backend.api.revealPath(where).catch(fail("Não deu para mostrar o arquivo")) } });
    } catch (e) {
      fail("Não deu para exportar a conversa")(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open={open}
      onClose={onClose}
      icon={IconUpload}
      title="Exportar conversa"
      description={`Salva as mensagens com ${name} num arquivo neste computador.`}
      width={460}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancelar
          </Button>
          <Button variant="primary" loading={busy} onClick={() => void run()}>
            Exportar…
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <div>
          <div className="mb-2 text-[14px] text-fg">Mídia</div>
          <Segmented<"no" | "yes">
            label="Mídia"
            value={media}
            onChange={setMedia}
            options={[
              { value: "no", label: "Sem mídia" },
              { value: "yes", label: "Incluir mídia" },
            ]}
          />
          {media === "yes" && <div className="mt-1.5 text-[12.5px] text-muted">Com mídia, o resultado é um .zip com o arquivo da conversa e as mídias já baixadas.</div>}
        </div>
        <div>
          <div className="mb-2 text-[14px] text-fg">Formato</div>
          <Segmented<ExportFormat>
            label="Formato"
            value={format}
            onChange={setFormat}
            options={[
              { value: "txt", label: ".txt" },
              { value: "html", label: ".html" },
              { value: "json", label: ".json" },
            ]}
          />
          <div className="mt-1.5 text-[12.5px] text-muted">
            {format === "txt" ? "Texto no formato do WhatsApp (abre em qualquer editor)." : format === "html" ? "Página para abrir no navegador, com as bolhas." : "Dados estruturados, para programas."}
          </div>
        </div>
      </div>
    </Modal>
  );
}

function ReportDialog({ open, jid, name, group, onClose, onBlocked }: { open: boolean; jid: Jid; name: string; group: boolean; onClose: () => void; onBlocked: () => void }) {
  const [block, setBlock] = useState(!group);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) setBlock(!group);
  }, [open, group]);
  const run = async () => {
    setBusy(true);
    try {
      await backend.api.reportChat(jid, !group && block);
      if (!group && block) onBlocked();
      toast.success(!group && block ? `${name} foi denunciado e bloqueado` : `${name} foi denunciado`);
      onClose();
    } catch (e) {
      fail("Não deu para denunciar")(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open={open}
      onClose={onClose}
      icon={IconWarning}
      danger
      title={`Denunciar ${name}?`}
      description="As 5 mensagens mais recentes desta conversa serão enviadas ao WhatsApp. Ninguém na conversa é avisado."
      width={440}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancelar
          </Button>
          <Button variant="danger" loading={busy} onClick={() => void run()}>
            Denunciar
          </Button>
        </>
      }
    >
      {!group && (
        <button type="button" role="checkbox" aria-checked={block} onClick={() => setBlock(!block)} className="flex items-center gap-3 rounded-lg py-1.5 text-left text-[15px] text-fg">
          <span className={cx("fz-checkbox", block && "is-on")} aria-hidden>
            {block && <IconCheck size={14} strokeWidth={3} />}
          </span>
          Bloquear contato
        </button>
      )}
    </Modal>
  );
}

function NewListDialog({ open, onClose, onCreated }: { open: boolean; onClose: () => void; onCreated: (l: ChatList) => void }) {
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) setName("");
  }, [open]);
  const run = async () => {
    if (!name.trim()) return;
    setBusy(true);
    try {
      const l = await backend.api.createChatList(name.trim(), null);
      onCreated(l);
      toast.success(`Lista “${l.name}” criada`);
      onClose();
    } catch (e) {
      fail("Não deu para criar a lista")(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal
      open={open}
      onClose={onClose}
      icon={IconLabel}
      title="Nova lista"
      description="A conversa entra na lista nova. As listas aparecem como filtros na lista de conversas."
      width={420}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancelar
          </Button>
          <Button variant="primary" loading={busy} disabled={!name.trim()} onClick={() => void run()}>
            Criar lista
          </Button>
        </>
      }
    >
      <TextField
        value={name}
        onChange={setName}
        placeholder="Nome da lista (ex.: Trabalho)"
        aria-label="Nome da lista"
        data-autofocus
        maxLength={40}
        onKeyDown={(e) => e.key === "Enter" && void run()}
      />
    </Modal>
  );
}
