// "Dados da mensagem", como no WhatsApp: a bolha sobre o papel de parede da conversa e, para
// mensagens nossas, quem leu ("Lida por") e quem recebeu ("Entregue para"), com a hora de cada
// um e os "N restantes"; em conversa direta, só "Lida" e "Entregue" com a hora.
import { useEffect, useState, type ReactNode } from "react";
import { IconClose } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Message, MessageInfo, MessageStatus, Recipient } from "@/lib/types";
import { backend } from "./backend";
import { MessageBubble } from "./Bubble";
import { ChatBackdrop, useChatBackground } from "./ChatBackdrop";
import { dateTime, dayLabel, fileSize, phoneFromJid, timeHM } from "./labels";
import { MEDIA_LABEL } from "./messages";
import { Ticks } from "./Ticks";
import { useChatStore } from "./store";
import { Avatar, IconButton, Modal, Spinner } from "@/components";

/** "Hoje às 23:47", "Ontem às 08:10", "segunda-feira às 14:05", "3 de março às 09:00". */
export function receiptTime(ts: number, now = new Date()): string {
  const day = dayLabel(new Date(ts * 1000), now);
  return `${day} às ${timeHM(ts)}`;
}

export function MessageInfoDialog({ message, onClose }: { message: Message | null; onClose: () => void }) {
  return (
    <Modal open={!!message} onClose={onClose} bare width={440} height={680}>
      {message && <Body message={message} onClose={onClose} />}
    </Modal>
  );
}

function Body({ message, onClose }: { message: Message; onClose: () => void }) {
  const ownJid = useChatStore((s) => s.ownJid);
  const background = useChatBackground(message.key.chat);
  const group = message.key.chat.endsWith("@g.us");
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="fz-fwd-head">
        <IconButton icon={IconClose} label="Fechar" size={36} onClick={onClose} />
        <h2 className="min-w-0 flex-1 truncate text-[17px] font-medium text-fg">Dados da mensagem</h2>
      </div>
      {/* O foco inicial vai para a lista (rola pelo teclado), não para o X. */}
      <div className="min-h-0 flex-1 overflow-y-auto outline-none" tabIndex={-1} data-autofocus>
        <div className="fz-info-preview">
          <ChatBackdrop background={background} />
          <div className="relative">
            <MessageBubble message={message} firstOfRun group={group && !message.key.fromMe} ownJid={ownJid} chatAvatar={null} fresh={false} />
          </div>
        </div>
        {message.key.fromMe && message.content.type !== "revoked" ? <Receipts message={message} /> : <Details message={message} />}
      </div>
    </div>
  );
}

function Receipts({ message }: { message: Message }) {
  const [info, setInfo] = useState<MessageInfo | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  // O status muda quando chega recibo: relê para a lista acompanhar.
  useEffect(() => {
    let alive = true;
    backend.api
      .getMessageInfo(message.key)
      .then((i) => alive && setInfo(i))
      .catch((e) => alive && setFailed(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [message.key, message.status]);

  if (failed) return <p className="px-6 py-5 text-[14px] text-muted">Não deu para ler os recibos: {failed}</p>;
  if (!info)
    return (
      <div className="flex justify-center py-8">
        <Spinner size={26} />
      </div>
    );

  const voice = message.content.type === "media" && message.content.media.kind === "voice";
  const read = info.recipients.filter((r) => r.readAt != null);
  const played = info.recipients.filter((r) => r.playedAt != null);
  const delivered = info.recipients.filter((r) => r.readAt == null && r.deliveredAt != null);

  if (!info.group) {
    // Recibo de antes desta versão: só o status da mensagem, sem hora.
    const r = info.recipients[0];
    const reached = (s: MessageStatus) => message.status === s || (s === "delivered" && (message.status === "read" || message.status === "played")) || (s === "read" && message.status === "played");
    const rows: [MessageStatus, string, number | null | undefined][] = [];
    if (voice && (r?.playedAt != null || message.status === "played")) rows.push(["played", "Reproduzida", r?.playedAt]);
    rows.push(["read", "Lida", r?.readAt ?? (reached("read") ? null : undefined)]);
    rows.push(["delivered", "Entregue", r?.deliveredAt ?? (reached("delivered") ? null : undefined)]);
    return (
      <div className="fz-info-sections">
        {rows.map(([status, label, at]) => (
          <div key={status} className="fz-info-direct">
            <Ticks status={status} />
            <span className="flex-1 text-[15px] text-fg">{label}</span>
            <span className="text-[14px] text-muted">{at ? receiptTime(at) : at === null ? "—" : ""}</span>
          </div>
        ))}
      </div>
    );
  }

  const expected = info.expected;
  const left = (n: number) => (expected == null ? null : Math.max(0, expected - n));
  const readLeft = left(read.length);
  const deliveredLeft = left(read.length + delivered.length);
  const playedLeft = left(played.length);
  return (
    <div className="fz-info-sections">
      {voice && (
        <Section status="played" title="Reproduzida por" people={played} at={(r) => r.playedAt!} remaining={playedLeft} />
      )}
      <Section status="read" title="Lida por" people={read} at={(r) => r.readAt!} remaining={readLeft} />
      <Section status="delivered" title="Entregue para" people={delivered} at={(r) => r.deliveredAt!} remaining={deliveredLeft} />
      {!info.recipients.length && message.status !== "sent" && (
        <p className="px-6 pt-1 text-[13px] text-muted">Os recibos desta mensagem chegaram antes de o aplicativo começar a guardá-los.</p>
      )}
    </div>
  );
}

function Section({ status, title, people, at, remaining }: { status: MessageStatus; title: string; people: Recipient[]; at: (r: Recipient) => number; remaining: number | null }) {
  return (
    <section className="fz-info-section">
      <h3>
        <Ticks status={status} />
        {title}
      </h3>
      {people.map((r) => (
        <Person key={r.jid} person={r} subtitle={receiptTime(at(r))} />
      ))}
      {remaining != null && remaining > 0 && <div className="fz-info-left">{remaining === 1 ? "1 restante" : `${remaining} restantes`}</div>}
      {!people.length && (remaining == null || remaining === 0) && <div className="fz-info-left">Ninguém ainda</div>}
    </section>
  );
}

function Person({ person, subtitle }: { person: Recipient; subtitle: ReactNode }) {
  const number = person.name.startsWith("+");
  return (
    <div className="fz-info-person">
      <Avatar url={person.avatarUrl} name={person.name} jid={person.jid} size={44} />
      <div className="min-w-0 flex-1">
        <div className="flex items-baseline gap-2">
          <span className="min-w-0 flex-1 truncate text-[16px] text-fg">{person.saved || number ? person.name : `~${person.name}`}</span>
          {!person.saved && !number && <span className="shrink-0 text-[13px] text-muted">{phoneFromJid(person.jid)}</span>}
        </div>
        <div className="truncate text-[13.5px] text-muted">{subtitle}</div>
      </div>
    </div>
  );
}

/** Mensagem recebida: quando chegou e o que é. */
function Details({ message }: { message: Message }) {
  const rows: [string, ReactNode][] = [];
  rows.push([message.key.fromMe ? "Enviada" : "Recebida", dateTime(message.timestamp)]);
  if (!message.key.fromMe) rows.push(["De", message.senderName]);
  if (message.edited) rows.push(["Editada", "Sim"]);
  const c = message.content;
  if (c.type === "media") {
    rows.push(["Tipo", MEDIA_LABEL[c.media.kind]]);
    if (c.media.fileName) rows.push(["Arquivo", c.media.fileName]);
    if (c.media.size) rows.push(["Tamanho", fileSize(c.media.size)]);
    if (c.media.width && c.media.height) rows.push(["Dimensões", `${c.media.width} × ${c.media.height}`]);
    rows.push(["Baixada", c.media.localPath ? "Sim" : "Não"]);
  }
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 px-6 py-5 text-[14px]">
      {rows.map(([k, v]) => (
        <div key={k} className="contents">
          <dt className="text-muted">{k}</dt>
          <dd className="min-w-0 break-words text-fg select-text">{v}</dd>
        </div>
      ))}
    </dl>
  );
}
