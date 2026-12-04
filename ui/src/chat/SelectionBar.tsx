// Modo "Selecionar mensagens": a barra que fica no lugar do compositor ("N selecionadas", ✕ e as
// ações Favoritar, Copiar, Encaminhar, Apagar) e os diálogos de encaminhar e apagar.
import { useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { IconClose, IconCopy, IconDelete, IconForward, IconStar, IconStarFilled } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Message } from "@/lib/types";
import { backend } from "./backend";
import { dateTime } from "./labels";
import { canRevoke, copyText, summaryOf } from "./messages";
import { dropMessages, patchStarred, stopSelecting, useChatStore } from "./store";
import { Button, IconButton, Modal } from "@/components";
import { canForward, openForward } from "./Forward";

/** "Apagar para todos" só vale até ~2 dias e meio depois do envio (limite do WhatsApp). */
const REVOKE_WINDOW_SECS = 60 * 3600;

/** Texto copiado: "[19/11/2026 14:03] Ana: oi", uma mensagem por linha. */
export function selectionText(messages: readonly Message[], ownName = "Você"): string {
  return messages
    .map((m) => {
      const who = m.key.fromMe ? ownName : m.senderName;
      const body = copyText(m) || summaryOf(m).text;
      return `[${dateTime(m.timestamp)}] ${who}: ${body}`;
    })
    .join("\n");
}

export function SelectionBar() {
  const messages = useChatStore((s) => s.messages);
  const selected = useChatStore((s) => s.selected);
  const chosen = useMemo(() => messages.filter((m) => selected[m.key.id]), [messages, selected]);
  const [remove, setRemove] = useState(false);
  const n = chosen.length;
  const allStarred = n > 0 && chosen.every((m) => m.starred);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !document.querySelector('[aria-modal="true"], [role="menu"]')) stopSelecting();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const star = () => {
    const ids = chosen.map((m) => m.key.id);
    const starred = !allStarred;
    patchStarred(ids, starred);
    backend.api
      .starMessages(
        chosen.map((m) => m.key),
        starred,
      )
      .then(() => toast.success(starred ? (n === 1 ? "Mensagem favoritada" : `${n} mensagens favoritadas`) : "Favorita removida"))
      .catch((e) => {
        patchStarred(ids, !starred);
        toast.error("Não deu para favoritar", { description: errorMessage(e) });
      });
  };

  const copy = () =>
    navigator.clipboard.writeText(selectionText(chosen)).then(
      () => {
        toast.success(n === 1 ? "Mensagem copiada" : `${n} mensagens copiadas`);
        stopSelecting();
      },
      () => toast.error("Não deu para copiar"),
    );

  return (
    <>
      <div className="fz-selbar" role="toolbar" aria-label="Mensagens selecionadas">
        <IconButton icon={IconClose} label="Cancelar seleção (Esc)" size={40} onClick={stopSelecting} />
        <span className="min-w-0 flex-1 text-[15px] text-fg" aria-live="polite">
          {n === 0 ? "Selecione mensagens" : n === 1 ? "1 selecionada" : `${n} selecionadas`}
        </span>
        <IconButton icon={allStarred ? IconStarFilled : IconStar} label={allStarred ? "Remover das favoritas" : "Favoritar"} size={40} disabled={!n} onClick={star} />
        <IconButton icon={IconCopy} label="Copiar" size={40} disabled={!n} onClick={() => void copy()} />
        <IconButton icon={IconForward} label="Encaminhar" size={40} disabled={!n || !chosen.every(canForward)} onClick={() => openForward(chosen)} />
        <IconButton icon={IconDelete} label="Apagar" size={40} disabled={!n} onClick={() => setRemove(true)} />
      </div>
      <DeleteDialog open={remove} messages={chosen} onClose={() => setRemove(false)} />
    </>
  );
}

function DeleteDialog({ open, messages, onClose }: { open: boolean; messages: Message[]; onClose: () => void }) {
  const [busy, setBusy] = useState<"me" | "all" | null>(null);
  const now = Date.now() / 1000;
  const forAll = messages.length > 0 && messages.every((m) => canRevoke(m) && now - m.timestamp <= REVOKE_WINDOW_SECS);
  const n = messages.length;
  const run = async (mode: "me" | "all") => {
    setBusy(mode);
    try {
      if (mode === "me") {
        await backend.api.deleteForMe(messages.map((m) => m.key));
        dropMessages(messages.map((m) => m.key.id));
      } else {
        for (const m of messages) await backend.api.revoke(m.key);
      }
      toast.success(n === 1 ? "Mensagem apagada" : `${n} mensagens apagadas`);
      onClose();
      stopSelecting();
    } catch (e) {
      toast.error("Não deu para apagar", { description: errorMessage(e) });
    } finally {
      setBusy(null);
    }
  };
  return (
    <Modal
      open={open}
      onClose={onClose}
      icon={IconDelete}
      danger
      title={n === 1 ? "Apagar mensagem?" : `Apagar ${n} mensagens?`}
      description={forAll ? "“Apagar para todos” troca as mensagens por “Você apagou esta mensagem” para todos na conversa." : "Somem só deste computador e dos seus aparelhos conectados."}
      width={460}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancelar
          </Button>
          <Button variant={forAll ? "secondary" : "danger"} loading={busy === "me"} disabled={!!busy} onClick={() => void run("me")}>
            Apagar para mim
          </Button>
          {forAll && (
            <Button variant="danger" loading={busy === "all"} disabled={!!busy} onClick={() => void run("all")}>
              Apagar para todos
            </Button>
          )}
        </>
      }
    />
  );
}
