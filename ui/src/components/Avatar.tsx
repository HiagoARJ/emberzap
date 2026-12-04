/**
 * Avatar de contato, grupo ou canal.
 *
 * API estável:
 *   <Avatar jid="5511…@s.whatsapp.net" name="Ana Souza" url={chat.avatarUrl} size={49}
 *           kind="direct|group|newsletter|broadcast" className? />
 *
 * Com `url`, mostra a foto (e cai para as iniciais se ela falhar). Sem foto: iniciais sobre uma
 * cor estável por JID (`avatarColor`); nome sem letras (só número) mostra o boneco, e grupo/canal
 * sem foto mostra o ícone do tipo. Decorativo (`aria-hidden`): o nome sempre está ao lado.
 */
import { memo, useEffect, useState } from "react";
import { IconAvatarPlaceholder, IconChannel, IconGroup } from "@/icons";
import { cn } from "@/lib/cn";
import { avatarColor, initials } from "@/lib/format";
import type { ChatKind } from "@/lib/types";

export interface AvatarProps {
  jid: string;
  name: string;
  url?: string | null;
  size?: number;
  kind?: ChatKind;
  className?: string;
}

export const Avatar = memo(function Avatar({ jid, name, url, size = 49, kind = "direct", className }: AvatarProps) {
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [url]);

  const box = cn("relative flex shrink-0 items-center justify-center overflow-hidden rounded-full select-none", className);
  if (url && !failed) {
    return (
      <span className={box} style={{ width: size, height: size }} aria-hidden>
        <img
          src={url}
          alt=""
          draggable={false}
          loading="lazy"
          decoding="async"
          onError={() => setFailed(true)}
          className="h-full w-full object-cover"
        />
      </span>
    );
  }

  const text = kind === "direct" ? initials(name) : "";
  const Fallback = kind === "group" ? IconGroup : kind === "newsletter" || kind === "broadcast" ? IconChannel : IconAvatarPlaceholder;
  const neutral = !text;
  return (
    <span
      className={cn(box, neutral ? "bg-surface-hover text-muted" : "text-white")}
      style={{ width: size, height: size, background: neutral ? undefined : avatarColor(jid) }}
      aria-hidden
    >
      {text ? (
        <span className="font-semibold tracking-[0.3px]" style={{ fontSize: Math.round(size * 0.38) }}>
          {text}
        </span>
      ) : (
        <Fallback size={Math.round(size * 0.52)} strokeWidth={1.6} />
      )}
    </span>
  );
});
