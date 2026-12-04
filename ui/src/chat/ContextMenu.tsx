// Menu de uma mensagem (botão direito, seta da bolha ou carinha ao lado): fileira de reações
// rápidas, as ações na ordem do WhatsApp e os diálogos de fixar, apagar e informações.
import { useEffect, useState } from "react";
import { create } from "zustand";
import { toast } from "sonner";
import { Button, ConfirmModal, Modal } from "@/components";
import {
  IconAdd,
  IconChats,
  IconCopy,
  IconDelete,
  IconDownload,
  IconEdit,
  IconExternal,
  IconFolder,
  IconForward,
  IconHeart,
  IconHeartOff,
  IconImage,
  IconInfo,
  IconPin,
  IconReply,
  IconReplyPrivately,
  IconReport,
  IconSelect,
  IconShare,
  IconStar,
  IconStarFilled,
  IconUnpin,
} from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Message } from "@/lib/types";
import { backend } from "./backend";
import { EmojiPicker } from "./EmojiPicker";
import { canForward, ForwardDialog, openForward } from "./Forward";
import { openFile, revealFile } from "./Media";
import { canEdit, canReact, canRevoke, copyText, MEDIA_LABEL, replyTargetOf } from "./messages";
import { MessageInfoDialog } from "./MessageInfo";
import { download, isOwn, openDirect, patchStarred, startEdit, startPrivateReply, startReply, startSelecting, useChatStore } from "./store";
import { cx, MenuItem, Popover, type Anchor } from "./ui";

export const QUICK_REACTIONS = ["👍", "❤️", "😂", "😮", "😢", "🙏"];

interface MenuState {
  target: { id: string; anchor: Anchor; mode: "full" | "react" } | null;
  confirmRevoke: string | null;
  confirmDelete: string | null;
  confirmReport: string | null;
  pinFor: string | null;
  info: string | null;
}

const useMenu = create<MenuState>(() => ({ target: null, confirmRevoke: null, confirmDelete: null, confirmReport: null, pinFor: null, info: null }));

export function openMessageMenu(id: string, anchor: Anchor, mode: "full" | "react" = "full") {
  useMenu.setState({ target: { id, anchor, mode } });
}

const close = () => useMenu.setState({ target: null });

/** "Dados da mensagem" direto (laboratório). */
export function openMessageInfo(id: string) {
  useMenu.setState({ info: id });
}

function useMessage(id: string | null | undefined): Message | null {
  return useChatStore((s) => (id ? (s.messages.find((m) => m.key.id === id) ?? null) : null));
}

export function MessageMenu() {
  const target = useMenu((s) => s.target);
  const message = useMessage(target?.id);
  return (
    <>
      <Popover open={!!target && !!message} anchor={target?.anchor ?? null} onClose={close} label="Opções da mensagem" className="fz-msg-menu">
        {target && message && <MenuBody key={target.id} message={message} mode={target.mode} />}
      </Popover>
      <RevokeDialog />
      <DeleteDialog />
      <ReportDialog />
      <PinDialog />
      <InfoDialog />
      <ForwardDialog />
    </>
  );
}

const fail = (what: string) => (e: unknown) => toast.error(what, { description: errorMessage(e) });

function react(message: Message, emoji: string) {
  close();
  const ownJid = useChatStore.getState().ownJid;
  const mine = message.reactions.find((r) => isOwn(r.sender, ownJid));
  const value = mine?.emoji === emoji ? "" : emoji;
  backend.api.react(message.key, value).catch(fail("Não deu para reagir"));
}

/** Imagem (foto ou figurinha) para a área de transferência. O Windows só aceita PNG pelo
 *  navegador, então a figurinha (WebP) e a foto (JPEG) passam por um canvas. */
async function copyImage(url: string) {
  const source = await (await fetch(url)).blob();
  const bitmap = await createImageBitmap(source);
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  canvas.getContext("2d")!.drawImage(bitmap, 0, 0);
  const png = await new Promise<Blob>((resolve, reject) => canvas.toBlob((b) => (b ? resolve(b) : reject(new Error("imagem vazia"))), "image/png"));
  await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]);
}

async function saveAs(path: string, fileName: string) {
  const { save } = await import("@tauri-apps/plugin-dialog");
  const dest = await save({ title: "Salvar como", defaultPath: fileName });
  if (!dest) return;
  await backend.api.saveFileAs(path, dest);
  toast.success("Arquivo salvo");
}

function fileNameOf(path: string): string {
  return path.split(/[\\/]/).pop() || "arquivo";
}

function MenuBody({ message, mode }: { message: Message; mode: "full" | "react" }) {
  const [picking, setPicking] = useState(false);
  const ownJid = useChatStore((s) => s.ownJid);
  const chat = useChatStore((s) => s.chat);
  const pinned = useChatStore((s) => s.pinned.some((p) => p.message.key.id === message.key.id));
  const mine = message.reactions.find((r) => isOwn(r.sender, ownJid))?.emoji;
  const media = message.content.type === "media" ? message.content.media : null;
  const text = copyText(message);
  const now = Date.now() / 1000;
  const live = message.content.type !== "revoked" && message.content.type !== "system";
  // Em grupo, mensagem de outra pessoa: dá para falar com ela no particular.
  const fromOther = chat?.kind === "group" && !message.key.fromMe && !isOwn(message.sender, ownJid) && message.sender.endsWith("@s.whatsapp.net");
  const senderName = message.senderName || "contato";
  const image = media && (media.kind === "image" || media.kind === "sticker") ? media.localUrl : null;
  const [sticker, setSticker] = useState<{ id: string; favorite: boolean } | null>(null);
  useEffect(() => {
    if (media?.kind !== "sticker") return;
    let alive = true;
    backend.api.messageStickerFavorite(message.key).then(
      (s) => alive && setSticker(s),
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, [media?.kind, message.key]);

  if (picking) {
    return (
      <div className="w-[340px]">
        <EmojiPicker onPick={(e) => react(message, e)} />
      </div>
    );
  }

  const run = (action: () => void) => () => {
    close();
    action();
  };

  const copy = run(() =>
    navigator.clipboard.writeText(text).then(
      () => toast.success("Copiado"),
      () => toast.error("Não deu para copiar"),
    ),
  );

  return (
    <>
      {canReact(message) && (
        <div className="fz-quick-reactions" role="group" aria-label="Reagir">
          {QUICK_REACTIONS.map((e) => (
            <button key={e} type="button" role="menuitem" className={mine === e ? "is-mine" : undefined} aria-label={`Reagir com ${e}`} aria-pressed={mine === e} onClick={() => react(message, e)}>
              <span className="fz-emoji-glyph">{e}</span>
            </button>
          ))}
          <button type="button" role="menuitem" className="fz-quick-more" aria-label="Mais reações" title="Mais reações" onClick={() => setPicking(true)}>
            <IconAdd size={22} />
          </button>
        </div>
      )}
      {mode === "full" && (
        <div className="py-1.5">
          {canReact(message) && (
            <MenuItem icon={IconReply} onSelect={run(() => startReply(replyTargetOf(message)))}>
              Responder
            </MenuItem>
          )}
          {fromOther && canReact(message) && (
            <MenuItem icon={IconReplyPrivately} onSelect={run(() => startPrivateReply(replyTargetOf(message), chat?.displayName ?? "Grupo"))}>
              Responder em particular
            </MenuItem>
          )}
          {fromOther && (
            <MenuItem icon={IconChats} onSelect={run(() => openDirect(message.sender))}>
              Conversar com {senderName}
            </MenuItem>
          )}
          {text && (
            <MenuItem icon={IconCopy} onSelect={copy}>
              Copiar
            </MenuItem>
          )}
          {image && (
            <MenuItem icon={IconImage} onSelect={run(() => copyImage(image).then(() => toast.success("Imagem copiada"), fail("Não deu para copiar a imagem")))}>
              {media?.kind === "sticker" ? "Copiar imagem da figurinha" : "Copiar imagem"}
            </MenuItem>
          )}
          {canForward(message) && (
            <MenuItem icon={IconForward} onSelect={run(() => openForward([message]))}>
              Encaminhar
            </MenuItem>
          )}
          {canReact(message) &&
            (pinned ? (
              <MenuItem icon={IconUnpin} onSelect={run(() => backend.api.pinMessage(message.key, false, 0).catch(fail("Não deu para desafixar")))}>
                Desafixar
              </MenuItem>
            ) : (
              <MenuItem icon={IconPin} onSelect={run(() => useMenu.setState({ pinFor: message.key.id }))}>
                Fixar
              </MenuItem>
            ))}
          {live && (
            <MenuItem
              icon={message.starred ? IconStarFilled : IconStar}
              onSelect={run(() => {
                const starred = !message.starred;
                patchStarred([message.key.id], starred);
                backend.api.starMessages([message.key], starred).catch((e) => {
                  patchStarred([message.key.id], !starred);
                  fail("Não deu para favoritar")(e);
                });
              })}
            >
              {message.starred ? "Desfavoritar" : "Favoritar"}
            </MenuItem>
          )}
          {sticker && (
            <MenuItem
              icon={sticker.favorite ? IconHeartOff : IconHeart}
              onSelect={run(() =>
                backend.api.setStickerFavorite(sticker.id, !sticker.favorite).then(
                  () => toast.success(sticker.favorite ? "Removida das figurinhas favoritas" : "Adicionada às figurinhas favoritas"),
                  fail("Não deu para mudar as favoritas"),
                ),
              )}
            >
              {sticker.favorite ? "Remover dos Favoritos" : "Adicionar aos Favoritos"}
            </MenuItem>
          )}
          {canEdit(message, now) && (
            <MenuItem icon={IconEdit} onSelect={run(() => message.content.type === "text" && startEdit(message.key, message.content.text))}>
              Editar
            </MenuItem>
          )}
          {media && !media.localPath && (
            <MenuItem icon={IconDownload} onSelect={run(() => void download(message.key))}>
              Baixar
            </MenuItem>
          )}
          {media?.localPath && (
            <>
              <MenuItem icon={IconExternal} onSelect={run(() => openFile(media.localPath!))}>
                Abrir
              </MenuItem>
              <MenuItem icon={IconFolder} onSelect={run(() => revealFile(media.localPath!))}>
                Mostrar na pasta
              </MenuItem>
            </>
          )}
          <div className="fz-menu-sep" role="separator" />
          <MenuItem icon={IconSelect} onSelect={run(() => startSelecting(message.key.id))}>
            Selecionar
          </MenuItem>
          {media?.localPath && (
            <>
              <MenuItem icon={IconDownload} onSelect={run(() => saveAs(media.localPath!, media.fileName ?? fileNameOf(media.localPath!)).catch(fail("Não deu para salvar")))}>
                Salvar como…
              </MenuItem>
              <MenuItem icon={IconShare} onSelect={run(() => backend.api.shareFile(media.localPath!).catch(fail("Não deu para compartilhar")))}>
                Compartilhar
              </MenuItem>
            </>
          )}
          <MenuItem icon={IconInfo} onSelect={run(() => useMenu.setState({ info: message.key.id }))}>
            Dados da mensagem
          </MenuItem>
          <div className="fz-menu-sep" role="separator" />
          {!message.key.fromMe && live && (
            <MenuItem icon={IconReport} onSelect={run(() => useMenu.setState({ confirmReport: message.key.id }))}>
              Denunciar
            </MenuItem>
          )}
          <MenuItem icon={IconDelete} danger onSelect={run(() => useMenu.setState({ confirmDelete: message.key.id }))}>
            Apagar
          </MenuItem>
        </div>
      )}
    </>
  );
}

/** "Apagar": para mim (só neste aparelho e nos vinculados) ou, se for minha, para todos. */
function DeleteDialog() {
  const id = useMenu((s) => s.confirmDelete);
  const message = useMessage(id);
  const dismiss = () => useMenu.setState({ confirmDelete: null });
  const forMe = () => {
    if (message) backend.api.deleteForMe([message.key]).catch(fail("Não deu para apagar a mensagem"));
    dismiss();
  };
  const forAll = () => {
    if (message) backend.api.revoke(message.key).catch(fail("Não deu para apagar a mensagem"));
    dismiss();
  };
  const everyone = !!message && canRevoke(message);
  return (
    <Modal
      open={!!message}
      onClose={dismiss}
      icon={IconDelete}
      danger
      title="Apagar mensagem?"
      description={everyone ? "Para todos, ela vira “Você apagou esta mensagem” na conversa de todo mundo." : "Ela some só deste computador e dos seus aparelhos."}
      width={440}
      footer={
        <>
          <Button variant="ghost" onClick={dismiss}>
            Cancelar
          </Button>
          <Button variant={everyone ? "secondary" : "danger"} onClick={forMe}>
            Apagar para mim
          </Button>
          {everyone && (
            <Button variant="danger" onClick={forAll}>
              Apagar para todos
            </Button>
          )}
        </>
      }
    />
  );
}

function RevokeDialog() {
  const id = useMenu((s) => s.confirmRevoke);
  const message = useMessage(id);
  const dismiss = () => useMenu.setState({ confirmRevoke: null });
  const confirm = () => {
    if (message) backend.api.revoke(message.key).catch(fail("Não deu para apagar a mensagem"));
    dismiss();
  };
  return (
    <ConfirmModal
      open={!!message}
      onClose={dismiss}
      onConfirm={confirm}
      title="Apagar mensagem para todos?"
      description="A mensagem será substituída por “Você apagou esta mensagem” para todos nesta conversa."
      confirmLabel="Apagar para todos"
      icon={IconDelete}
      danger
    />
  );
}

/** "Denunciar" a partir de uma mensagem: denuncia a conversa (as últimas mensagens dela vão
 *  para o WhatsApp), como o menu da conversa faz. */
function ReportDialog() {
  const id = useMenu((s) => s.confirmReport);
  const message = useMessage(id);
  const chat = useChatStore((s) => s.chat);
  const [busy, setBusy] = useState(false);
  const dismiss = () => useMenu.setState({ confirmReport: null });
  const group = chat?.kind === "group";
  const who = group ? (chat?.displayName ?? "o grupo") : (message?.senderName ?? chat?.displayName ?? "o contato");
  const confirm = async () => {
    if (!message) return;
    setBusy(true);
    try {
      await backend.api.reportChat(message.key.chat, false);
      toast.success(`${who} foi denunciado`);
      dismiss();
    } catch (e) {
      fail("Não deu para denunciar")(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <ConfirmModal
      open={!!message}
      onClose={dismiss}
      onConfirm={() => void confirm()}
      title={`Denunciar ${who}?`}
      description="As 5 mensagens mais recentes desta conversa serão enviadas ao WhatsApp. Ninguém na conversa é avisado."
      confirmLabel="Denunciar"
      icon={IconReport}
      danger
      loading={busy}
    />
  );
}

const PIN_OPTIONS: { label: string; secs: number }[] = [
  { label: "24 horas", secs: 86_400 },
  { label: "7 dias", secs: 7 * 86_400 },
  { label: "30 dias", secs: 30 * 86_400 },
];

/** "Fixar": por quanto tempo, como no WhatsApp (o padrão é 7 dias). */
function PinDialog() {
  const id = useMenu((s) => s.pinFor);
  const message = useMessage(id);
  const [secs, setSecs] = useState(PIN_OPTIONS[1]!.secs);
  useEffect(() => {
    if (id) setSecs(PIN_OPTIONS[1]!.secs);
  }, [id]);
  const dismiss = () => useMenu.setState({ pinFor: null });
  const confirm = () => {
    if (message) backend.api.pinMessage(message.key, true, secs).catch(fail("Não deu para fixar"));
    dismiss();
  };
  return (
    <Modal
      open={!!message}
      onClose={dismiss}
      icon={IconPin}
      title="Por quanto tempo fixar?"
      description="Você pode desafixar quando quiser."
      width={380}
      footer={
        <>
          <Button variant="ghost" onClick={dismiss}>
            Cancelar
          </Button>
          <Button variant="primary" onClick={confirm}>
            Fixar
          </Button>
        </>
      }
    >
      <div role="radiogroup" aria-label="Tempo fixada" className="flex flex-col gap-1">
        {PIN_OPTIONS.map((o) => (
          <button key={o.secs} type="button" role="radio" aria-checked={secs === o.secs} onClick={() => setSecs(o.secs)} className="flex items-center gap-3 rounded-lg px-1 py-2 text-left text-[15px] text-fg hover:bg-fg/5">
            <span className={cx("fz-radio", secs === o.secs && "is-on")} aria-hidden />
            {o.label}
          </button>
        ))}
      </div>
    </Modal>
  );
}

function InfoDialog() {
  const id = useMenu((s) => s.info);
  const message = useMessage(id);
  return <MessageInfoDialog message={message} onClose={() => useMenu.setState({ info: null })} />;
}

/** Usado pela faixa de fixadas: rótulo curto do que a mensagem é. */
export function pinnedLabel(m: Message): string {
  if (m.content.type === "text") return m.content.text.replace(/[⁨⁩]/g, "").replace(/\s+/g, " ").trim();
  if (m.content.type === "media") return m.content.media.caption?.trim() || MEDIA_LABEL[m.content.media.kind];
  if (m.content.type === "location") return m.content.name ?? "Localização";
  if (m.content.type === "contactCard") return m.content.displayName;
  return "Mensagem";
}
