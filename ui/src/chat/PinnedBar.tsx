// Faixa das mensagens fixadas, logo abaixo do cabeçalho (como no WhatsApp): mostra uma por vez;
// clicar vai até a mensagem e passa para a próxima fixada; o botão à direita desafixa.
import { useState } from "react";
import { toast } from "sonner";
import { IconPin, IconUnpin } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import { backend } from "./backend";
import { pinnedLabel } from "./ContextMenu";
import { isOwn, jumpTo, useChatStore } from "./store";
import { cx } from "./ui";

export function PinnedBar() {
  const pinned = useChatStore((s) => s.pinned);
  const ownJid = useChatStore((s) => s.ownJid);
  const [index, setIndex] = useState(0);
  if (!pinned.length) return null;
  const current = pinned[index % pinned.length]!;
  const m = current.message;
  const who = m.key.fromMe || isOwn(m.sender, ownJid) ? "Você" : m.senderName;

  const go = () => {
    void jumpTo(m.key.id);
    setIndex((i) => (i + 1) % pinned.length);
  };
  const unpin = () => {
    backend.api.pinMessage(m.key, false, 0).catch((e) => toast.error("Não deu para desafixar", { description: errorMessage(e) }));
  };

  return (
    <div className="fz-pinned-bar">
      {pinned.length > 1 && (
        <span className="fz-pinned-dots" aria-hidden>
          {pinned.map((p, i) => (
            <span key={p.message.key.id} className={cx(i === index % pinned.length && "is-on")} />
          ))}
        </span>
      )}
      <button type="button" className="fz-pinned-main" onClick={go} title={pinned.length > 1 ? "Ir para a mensagem (clique de novo para a próxima fixada)" : "Ir para a mensagem"}>
        <IconPin size={16} className="shrink-0 text-muted" />
        <span className="min-w-0 truncate">
          <span className="font-medium text-fg">{who}: </span>
          <span className="text-muted">{pinnedLabel(m)}</span>
        </span>
      </button>
      <button type="button" className="fz-pinned-unpin" onClick={unpin} aria-label="Desafixar" title="Desafixar">
        <IconUnpin size={16} />
      </button>
    </div>
  );
}
