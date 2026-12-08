import { memo, useEffect, useMemo, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { IconCheck, IconChevronDown, IconContactCard, IconCopy, IconForward, IconForwarded, IconForwardedMany, IconLock, IconReaction, IconRefresh, IconRevoked, IconStarFilled, IconStatusFailed } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Jid, Message, MessageKey } from "@/lib/types";
import { AudioPlayer } from "./AudioPlayer";
import { backend } from "./backend";
import { openMessageMenu } from "./ContextMenu";
import { isEmojiOnly, parseInline, plain } from "./format";
import { dateTime, groupReactions, senderColor, timeHM } from "./labels";
import { Ticks } from "./Ticks";
import { DocumentCard, isLoadableSrc, SafeImg, StickerMedia, VisualMedia } from "./Media";
import { canForward, openForward } from "./Forward";
import { LinkCard } from "./LinkCard";
import { AlbumGrid, albumCaption } from "./Album";
import { useProfile } from "@/stores/profile";
import { messageById, summaryFromPreview, summaryOf, vcardPhone } from "./messages";
import { PreviewLine } from "./Preview";
import { RichText, openUrl } from "./RichText";
import { bareJid, expectOwnMessage, isOwn, jumpTo, openChatAt, openDirect, requestAvatar, toggleSelected, useChatStore } from "./store";
import { Avatar, Tooltip } from "@/components";
import { cx, Popover } from "./ui";

function Meta({ message, className }: { message: Message; className?: string }) {
  return (
    <span className={cx("fz-meta", className)}>
      {message.starred && message.content.type !== "revoked" && <IconStarFilled size={11} className="fz-meta-star" aria-label="Favoritada" />}
      {message.edited && message.content.type !== "revoked" && <span className="fz-meta-edited">editada</span>}
      <time title={dateTime(message.timestamp)}>{timeHM(message.timestamp)}</time>
      {message.key.fromMe && message.content.type !== "revoked" && <Ticks status={message.status} />}
    </span>
  );
}

/** Espaço no fim do texto do tamanho da hora + tiques, para o texto não passar por baixo dela. */
function MetaSpacer({ message }: { message: Message }) {
  const w = 36 + (message.edited ? 46 : 0) + (message.key.fromMe ? 20 : 0) + (message.starred ? 14 : 0);
  return <span className="fz-meta-spacer" style={{ width: w }} aria-hidden />;
}

/** Avatar do remetente em grupos; assina só a foto dele, para a bolha não redesenhar quando chega. */
const SenderAvatar = memo(function SenderAvatar({ jid, name }: { jid: Jid; name: string }) {
  const url = useChatStore((s) => s.avatars.get(jid) ?? null);
  useEffect(() => {
    if (!url) requestAvatar(jid, useChatStore.getState().jid);
  }, [jid, url]);
  return <Avatar name={name} jid={jid} url={url} size={28} />;
});

function quoteColor(sender: Jid, own: boolean) {
  return own ? "var(--accent)" : senderColor(bareJid(sender));
}

/** Miniatura da mensagem citada (foto, vídeo, figurinha), quando ela está carregada. */
function quotedThumb(original: Message | undefined): string | null {
  if (original?.content.type !== "media") return null;
  const m = original.content.media;
  if (m.kind !== "image" && m.kind !== "video" && m.kind !== "gif" && m.kind !== "sticker") return null;
  if (isLoadableSrc(m.thumbnail)) return m.thumbnail;
  return m.kind === "image" || m.kind === "sticker" ? m.localUrl : null;
}

function QuoteBlock({ message, ownJid }: { message: Message; ownJid: Jid | null }) {
  const q = message.quoted!;
  const own = isOwn(q.sender, ownJid);
  // Citação de outra conversa (resposta em particular a um grupo): "Nome · Grupo", e o clique
  // abre o grupo na mensagem citada. Status não abre (não é uma conversa).
  const other = q.chat && q.chat !== message.key.chat ? q.chat : null;
  const name = `${own ? "Você" : q.senderName}${other && q.chatName ? ` · ${q.chatName}` : ""}`;
  const open = () => {
    if (!other) return void jumpTo(q.id);
    if (other !== "status@broadcast") openChatAt(other, q.id);
  };
  // A original, se já carregada, dá o tipo exato e a miniatura; senão vale a prévia do backend.
  // Leitura sem assinatura: a citação não precisa redesenhar a cada mudança da loja.
  const { summary, thumb } = useMemo(() => {
    const original = messageById(useChatStore.getState().messages, q.id);
    const s = original && original.content.type !== "revoked" ? summaryOf(original) : summaryFromPreview(q.preview);
    const text = s.kind === "text" || s.kind === "system" ? plain(parseInline(s.text.replace(/\n+/g, " "))) : s.text;
    return { summary: { kind: s.kind, text: text || "Mensagem" }, thumb: quotedThumb(original) };
  }, [q.id, q.preview]);
  return (
    <button type="button" className="fz-quote" style={{ ["--q" as string]: quoteColor(q.sender, own) }} onClick={open} title={other ? `Abrir em ${q.chatName ?? "outra conversa"}` : "Ir para a mensagem original"}>
      <span className="fz-quote-body">
        <span className="fz-quote-name">{name}</span>
        <PreviewLine summary={summary} className="fz-quote-text" />
      </span>
      <SafeImg className="fz-quote-thumb" src={thumb} alt="" loading="lazy" fallback={null} />
    </button>
  );
}

function Reactions({ message, ownJid }: { message: Message; ownJid: Jid | null }) {
  const groups = useMemo(() => groupReactions(message.reactions), [message.reactions]);
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  if (!groups.length) return null;
  const total = groups.reduce((n, g) => n + g.senders.length, 0);
  const who = (jid: Jid, name: string) => (isOwn(jid, ownJid) ? "Você" : name);
  const tip = groups.map((g) => `${g.emoji} ${g.senders.map((s) => who(s.jid, s.name)).join(", ")}`).join("\n");
  const mine = groups.find((g) => g.senders.some((s) => isOwn(s.jid, ownJid)));
  const remove = () => {
    setAnchor(null);
    backend.api.react(message.key, "").catch((e) => toast.error("Não deu para remover a reação", { description: errorMessage(e) }));
  };
  return (
    <>
      <Tooltip content={anchor ? null : <span className="whitespace-pre-line">{tip}</span>} side="bottom" className="fz-reactions-anchor">
        <button type="button" className="fz-reactions" aria-label={`Reações: ${tip.replace(/\n/g, "; ")}`} onClick={(e) => setAnchor(e.currentTarget)}>
          {groups.slice(0, 3).map((g) => (
            <span key={g.emoji} className="fz-emoji-glyph">
              {g.emoji}
            </span>
          ))}
          {total > 1 && <span className="fz-reactions-count">{total}</span>}
        </button>
      </Tooltip>
      <Popover open={!!anchor} anchor={anchor} onClose={() => setAnchor(null)} label="Reações" role="dialog" placement="bottom-start" className="fz-reaction-list">
        <div className="px-3 pt-2.5 pb-1 text-[13px] text-muted">{total === 1 ? "1 reação" : `${total} reações`}</div>
        {groups.flatMap((g) =>
          g.senders.map((s) => {
            const me = isOwn(s.jid, ownJid);
            return (
              <button key={`${g.emoji}-${s.jid}`} type="button" role="menuitem" className="fz-reaction-row" disabled={!me} onClick={me ? remove : undefined}>
                <Avatar name={who(s.jid, s.name)} jid={s.jid} size={32} />
                <span className="min-w-0 flex-1 text-left">
                  <span className="block truncate text-[14.5px] text-fg">{who(s.jid, s.name)}</span>
                  {me && <span className="block text-[12px] text-muted">Clique para remover</span>}
                </span>
                <span className="fz-emoji-glyph text-[20px]">{g.emoji}</span>
              </button>
            );
          }),
        )}
        {!mine && <div className="h-1.5" />}
      </Popover>
    </>
  );
}

/** Pseudo-mapa desenhado a partir das coordenadas: sem imagem externa, mas reconhecível. */
function MapArt({ lat, lon }: { lat: number; lon: number }) {
  const seed = Math.abs(Math.round(lat * 1000) * 31 + Math.round(lon * 1000) * 17);
  const r = (n: number) => ((seed * (n + 7) * 9301 + 49297) % 233280) / 233280;
  const roads = Array.from({ length: 5 }, (_, i) => ({ y: 10 + r(i) * 130, a: (r(i + 10) - 0.5) * 40 }));
  return (
    <svg viewBox="0 0 270 150" className="fz-map" aria-hidden preserveAspectRatio="xMidYMid slice">
      <rect width="270" height="150" className="fz-map-land" />
      <path d={`M0 ${100 + r(20) * 30} C 70 ${80 + r(21) * 40}, 150 ${130 + r(22) * 20}, 270 ${95 + r(23) * 40} L270 150 L0 150 Z`} className="fz-map-water" />
      <rect x={20 + r(30) * 150} y={14 + r(31) * 40} width={50} height={34} rx={6} className="fz-map-park" />
      {roads.map((road, i) => (
        <path key={i} d={`M-10 ${road.y} L280 ${road.y + road.a}`} className={i % 2 ? "fz-map-road" : "fz-map-road is-main"} />
      ))}
      {[0, 1, 2].map((i) => {
        const x = 30 + r(i + 40) * 210;
        return <path key={`v${i}`} d={`M${x} -10 L${x + (r(i + 50) - 0.5) * 60} 160`} className="fz-map-road" />;
      })}
      <g transform="translate(135 66)">
        <ellipse cx="0" cy="16" rx="7" ry="2.5" className="fz-map-shadow" />
        <path d="M0 16 C -3 8, -12 2, -12 -7 A12 12 0 1 1 12 -7 C 12 2, 3 8, 0 16 Z" className="fz-map-pin" />
        <circle cx="0" cy="-7" r="4.5" fill="#fff" />
      </g>
    </svg>
  );
}

const osmUrl = (lat: number, lon: number) => `https://www.openstreetmap.org/?mlat=${lat}&mlon=${lon}#map=16/${lat}/${lon}`;

function Location({ message, lat, lon, name }: { message: Message; lat: number; lon: number; name: string | null }) {
  const url = osmUrl(lat, lon);
  return (
    <div className="fz-location">
      <button type="button" className="fz-location-map" onClick={() => openUrl(url)} aria-label="Abrir localização no mapa">
        <MapArt lat={lat} lon={lon} />
      </button>
      <div className="px-1.5 pt-1.5">
        {name && <div className="text-[14.2px] font-medium text-fg">{name}</div>}
        <div className="text-[12.5px] text-[var(--meta)] tabular-nums select-text">
          {lat.toFixed(5)}, {lon.toFixed(5)}
        </div>
        <button type="button" className="wa-link mt-0.5 text-[14px]" onClick={() => openUrl(url)}>
          Abrir no mapa
        </button>
        <MetaSpacer message={message} />
      </div>
    </div>
  );
}

function ContactCardView({ message, displayName, vcard }: { message: Message; displayName: string; vcard: string }) {
  const phone = vcardPhone(vcard);
  const copy = () => {
    if (!phone) return;
    navigator.clipboard.writeText(phone).then(
      () => toast.success("Número copiado"),
      () => toast.error("Não deu para copiar"),
    );
  };
  return (
    <div className="fz-contact">
      <div className="flex items-center gap-3 px-1.5 pt-1 pb-2.5">
        <Avatar name={displayName} jid={phone ?? displayName} size={44} />
        <div className="min-w-0">
          <div className="truncate text-[15px] text-fg">{displayName}</div>
          <div className="text-[13px] text-[var(--meta)]">{phone ?? "Cartão de contato"}</div>
        </div>
        <IconContactCard size={18} className="ml-auto shrink-0 text-[var(--meta)]" />
      </div>
      <div className="fz-contact-actions">
        <button type="button" onClick={copy} disabled={!phone}>
          <IconCopy size={16} />
          Copiar número
        </button>
      </div>
      <Meta message={message} className="fz-meta-inline" />
    </div>
  );
}

const graphemes = new Intl.Segmenter("pt-BR", { granularity: "grapheme" });

/** "Só emoji?" por texto: segmentar grafemas a cada remontagem da bolha (rolar) custa. */
const emojiOnly = new Map<string, boolean>();
function isEmojiOnlyCached(text: string): boolean {
  let v = emojiOnly.get(text);
  if (v === undefined) {
    v = isEmojiOnly(text);
    if (emojiOnly.size > 4000) emojiOnly.clear();
    emojiOnly.set(text, v);
  }
  return v;
}

function bigEmojiClass(text: string): string {
  const n = Array.from(graphemes.segment(text.trim())).filter((s) => s.segment.trim()).length;
  return n === 1 ? "is-1" : n === 2 ? "is-2" : "is-3";
}

type Layout = "bubble" | "media" | "bare";

interface RenderCtx {
  /** Foto da conversa (direta), para a voz recebida. */
  avatarUrl: string | null;
  ownAvatar: string | null;
  ownJid: Jid | null;
  album?: readonly Message[];
}

function renderContent(message: Message, ctx: RenderCtx): { node: ReactNode; layout: Layout; meta: "inline" | "below" | "none" } {
  const c = message.content;
  const spacer = <MetaSpacer message={message} />;
  if (ctx.album && ctx.album.length > 1) {
    const text = albumCaption(ctx.album);
    const caption = text ? <RichText text={text} mentions={ctx.album.flatMap((a) => a.mentions ?? [])} tail={spacer} className="fz-caption" /> : null;
    return {
      node: (
        <>
          <AlbumGrid items={ctx.album} overlay={caption ? undefined : <Meta message={message} />} />
          {caption}
        </>
      ),
      layout: "media",
      meta: caption ? "inline" : "none",
    };
  }
  switch (c.type) {
    case "text":
      if (isEmojiOnlyCached(c.text)) {
        return { node: <span className={cx("fz-big-emoji fz-emoji-glyph", bigEmojiClass(c.text))}>{c.text.trim()}</span>, layout: "bubble", meta: "inline" };
      }
      if (message.linkPreview) {
        // Cartão grande ocupa a largura da bolha (como mídia, com o texto de legenda embaixo).
        const large = message.linkPreview.large;
        return {
          node: (
            <>
              <LinkCard preview={message.linkPreview} />
              <RichText text={c.text} mentions={message.mentions} tail={spacer} className={large ? "fz-caption" : undefined} />
            </>
          ),
          layout: large ? "media" : "bubble",
          meta: "inline",
        };
      }
      return { node: <RichText text={c.text} mentions={message.mentions} tail={spacer} />, layout: "bubble", meta: "inline" };
    case "media": {
      const m = c.media;
      const caption = m.caption?.trim() ? <RichText text={m.caption} mentions={message.mentions} tail={spacer} className="fz-caption" /> : null;
      switch (m.kind) {
        case "image":
        case "video":
        case "gif":
          return {
            node: (
              <>
                <VisualMedia message={message} media={m} overlay={caption ? undefined : <Meta message={message} />} />
                {caption}
              </>
            ),
            layout: "media",
            meta: caption ? "inline" : "none",
          };
        case "sticker":
          return { node: <StickerMedia message={message} media={m} meta={<Meta message={message} className="fz-meta-pill" />} />, layout: "bare", meta: "none" };
        case "document":
          return {
            node: <DocumentCard message={message} media={m} caption={m.caption?.trim() ? <RichText text={m.caption} mentions={message.mentions} className="fz-caption" /> : null} meta={<Meta message={message} />} />,
            layout: "media",
            meta: "none",
          };
        case "audio":
        case "voice": {
          const own = message.key.fromMe;
          const avatar =
            m.kind !== "voice"
              ? null
              : own
                ? { url: ctx.ownAvatar, name: "Você", jid: ctx.ownJid ?? bareJid(message.sender) }
                : { url: ctx.avatarUrl, name: message.senderName, jid: bareJid(message.sender) };
          return {
            node: (
              <>
                <AudioPlayer message={message} media={m} avatar={avatar} meta={caption ? undefined : <Meta message={message} />} />
                {caption}
              </>
            ),
            layout: "bubble",
            meta: caption ? "inline" : "none",
          };
        }
      }
      break;
    }
    case "location":
      return { node: <Location message={message} lat={c.latitude} lon={c.longitude} name={c.name} />, layout: "media", meta: "inline" };
    case "contactCard":
      return { node: <ContactCardView message={message} displayName={c.displayName} vcard={c.vcard} />, layout: "media", meta: "none" };
    case "revoked":
      return {
        node: (
          <span className="fz-revoked">
            <IconRevoked size={16} />
            {message.key.fromMe ? "Você apagou esta mensagem" : "Esta mensagem foi apagada"}
            {spacer}
          </span>
        ),
        layout: "bubble",
        meta: "inline",
      };
    case "unsupported":
      return {
        node: (
          <span className="fz-unsupported">
            Este tipo de mensagem ({c.what}) ainda não é exibido aqui. Veja no celular.
            {spacer}
          </span>
        ),
        layout: "bubble",
        meta: "inline",
      };
    case "system":
      break;
  }
  return { node: null, layout: "bubble", meta: "none" };
}

async function resend(message: Message, ownJid: Jid | null) {
  const { api } = backend;
  const c = message.content;
  const quoted: MessageKey | null = message.quoted
    ? (useChatStore.getState().messages.find((m) => m.key.id === message.quoted!.id)?.key ?? { chat: message.key.chat, id: message.quoted.id, fromMe: isOwn(message.quoted.sender, ownJid) })
    : null;
  try {
    if (c.type === "text") await api.sendText(message.key.chat, c.text, quoted);
    else if (c.type === "media" && c.media.localPath) await api.sendMedia(message.key.chat, c.media.localPath, c.media.kind, c.media.caption);
    else throw new Error("Esta mensagem não pode ser reenviada daqui.");
    expectOwnMessage();
  } catch (e) {
    toast.error("Não deu para reenviar", { description: errorMessage(e) });
  }
}

export interface BubbleProps {
  message: Message;
  firstOfRun: boolean;
  group: boolean;
  ownJid: Jid | null;
  chatAvatar: string | null;
  fresh: boolean;
  /** Álbum: todas as mídias da bolha (`message` é a última). */
  album?: readonly Message[];
}

const sameList = (a: readonly Message[] | undefined, b: readonly Message[] | undefined) => a === b || (!!a && !!b && a.length === b.length && a.every((m, i) => m === b[i]));

/** A loja troca o objeto da mensagem só quando ela muda (status, reação, download): comparar a
 *  referência basta, e rolar a lista não redesenha bolha nenhuma. */
const sameBubble = (a: BubbleProps, b: BubbleProps) =>
  a.message === b.message &&
  a.firstOfRun === b.firstOfRun &&
  a.group === b.group &&
  a.ownJid === b.ownJid &&
  a.chatAvatar === b.chatAvatar &&
  a.fresh === b.fresh &&
  sameList(a.album, b.album);

export const MessageBubble = memo(function MessageBubble({ message, firstOfRun, group, ownJid, chatAvatar, fresh, album }: BubbleProps) {
  const highlighted = useChatStore((s) => s.highlightId === message.key.id || (!!album && album.some((m) => m.key.id === s.highlightId)));
  const selecting = useChatStore((s) => s.selecting);
  const items = album ?? [message];
  const selected = useChatStore((s) => s.selecting && items.every((m) => s.selected[m.key.id]));
  const ownAvatar = useProfile((s) => s.profile?.avatarUrl ?? null);
  const out = message.key.fromMe;
  const { node, layout, meta } = renderContent(message, { avatarUrl: group ? null : chatAvatar, ownAvatar, ownJid, album });
  const showName = group && !out && firstOfRun && layout !== "bare";
  const tail = firstOfRun && layout !== "bare";
  const canMenu = message.content.type !== "system";

  const onContextMenu = (e: React.MouseEvent) => {
    if (!canMenu) return;
    // Com texto selecionado, o menu nativo (copiar a seleção) é mais útil que o nosso.
    const sel = window.getSelection();
    if (sel && !sel.isCollapsed && e.currentTarget.contains(sel.anchorNode)) return;
    e.preventDefault();
    openMessageMenu(message.key.id, { x: e.clientX, y: e.clientY });
  };

  // Selecionando: a linha inteira marca/desmarca (o álbum vai junto) e nada dentro dela reage.
  const toggle = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    const ids = items.map((m) => m.key.id);
    const s = useChatStore.getState().selected;
    const all = ids.every((id) => s[id]);
    for (const id of ids) if (!!s[id] === all) toggleSelected(id);
  };

  return (
    <div
      className={cx("fz-row", out ? "is-out" : "is-in", firstOfRun && "is-first", items.some((m) => m.reactions.some((r) => r.emoji)) && "has-reactions", fresh && "fz-enter", selecting && "is-selecting", selected && "is-selected")}
      onClickCapture={selecting && canMenu ? toggle : undefined}
      onContextMenuCapture={selecting ? (e) => e.preventDefault() : undefined}
    >
      {selecting && canMenu && (
        <span className={cx("fz-row-check fz-checkbox", selected && "is-on")} role="checkbox" aria-checked={selected} aria-label="Selecionar mensagem">
          {selected && <IconCheck size={14} strokeWidth={3} />}
        </span>
      )}
      {group && !out && (
        <span className="fz-row-avatar">{firstOfRun && <SenderAvatar name={message.senderName} jid={bareJid(message.sender)} />}</span>
      )}
      <div className={cx("fz-bubble-wrap", layout === "media" && "is-media-wrap")}>
        <div
          className={cx("fz-bubble", `is-${layout}`, tail && "has-tail", highlighted && "is-highlight", message.status === "failed" && "is-failed")}
          onContextMenu={onContextMenu}
          data-message-id={message.key.id}
        >
          {tail && (
            <svg className="fz-tail" viewBox="0 0 8 13" width="8" height="13" aria-hidden>
              {out ? <path d="M5.188 1H0v11.193l6.467-8.625C7.526 2.156 6.958 1 5.188 1z" /> : <path d="M1.533 3.568 8 12.193V1H2.812C1.042 1 .474 2.156 1.533 3.568z" />}
            </svg>
          )}
          {showName && (
            // Como no WhatsApp: clicar no nome abre a conversa particular com a pessoa.
            <button
              type="button"
              className="fz-sender is-link"
              style={{ color: senderColor(bareJid(message.sender)) }}
              title={`Conversar com ${message.senderName}`}
              onClick={(e) => {
                e.stopPropagation();
                openDirect(message.sender);
              }}
            >
              {message.senderName}
            </button>
          )}
          {message.forwarded && message.forwarded !== "no" && message.content.type !== "revoked" && (
            <div className={cx("fz-forwarded", layout !== "bubble" && "is-media")}>
              {message.forwarded === "many" ? <IconForwardedMany size={15} /> : <IconForwarded size={15} />}
              {message.forwarded === "many" ? "Encaminhada com frequência" : "Encaminhada"}
            </div>
          )}
          {message.quoted && <QuoteBlock message={message} ownJid={ownJid} />}
          <div className="fz-content">{node}</div>
          {meta === "inline" && <Meta message={message} className="fz-meta-float" />}
          {canMenu && (
            <button type="button" className="fz-bubble-menu" aria-label="Opções da mensagem" title="Opções" onClick={(e) => openMessageMenu(message.key.id, e.currentTarget.getBoundingClientRect())}>
              <IconChevronDown size={18} />
            </button>
          )}
        </div>
        {meta === "below" && <Meta message={message} className="fz-meta-pill" />}
        {canMenu && message.status !== "failed" && message.content.type !== "revoked" && (
          <button
            type="button"
            className="fz-react-hover"
            aria-label="Reagir"
            title="Reagir"
            onClick={(e) => openMessageMenu(message.key.id, e.currentTarget.getBoundingClientRect(), "react")}
          >
            <IconReaction size={18} />
          </button>
        )}
        {canMenu && items.every(canForward) && (
          <button type="button" className="fz-forward-hover" aria-label="Encaminhar" title="Encaminhar" onClick={() => openForward([...items])}>
            <IconForward size={18} />
          </button>
        )}
        {album ? (
          <div className="fz-album-reactions">
            {album
              .filter((m) => m.reactions.some((r) => r.emoji))
              .map((m) => (
                <Reactions key={m.key.id} message={m} ownJid={ownJid} />
              ))}
          </div>
        ) : (
          <Reactions message={message} ownJid={ownJid} />
        )}
        {message.status === "failed" && (
          <div className="fz-failed">
            <IconStatusFailed size={14} />
            Não enviada
            <button type="button" onClick={() => void resend(message, ownJid)}>
              <IconRefresh size={14} />
              Tentar novamente
            </button>
          </div>
        )}
      </div>
    </div>
  );
}, sameBubble);

/** Aviso do sistema. O de criptografia ganha o cadeado e o tom amarelado, como no WhatsApp. */
export const SystemRow = memo(function SystemRow({ text }: { text: string }) {
  const e2e = /criptografia de ponta a ponta/i.test(text);
  return (
    <div className="fz-system">
      <span className={e2e ? "is-e2e" : undefined}>
        {e2e && <IconLock size={12} className="fz-system-lock" />}
        {text}
      </span>
    </div>
  );
});

export const DayRow = memo(function DayRow({ label }: { label: string }) {
  return (
    <div className="fz-day">
      <span>{label}</span>
    </div>
  );
});
