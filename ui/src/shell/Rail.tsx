/**
 * Trilho de navegação (60 px) à esquerda, no modelo do WhatsApp Desktop:
 *   Conversas · Ligações · Status · Canais · Comunidades | Arquivadas  ...  Mídia · Configurações · Perfil
 *
 * Item ligado: círculo mais claro e ícone preenchido (`.fz-rail-btn[aria-current]` no CSS).
 * Pontos verdes: Status (há status não visto) e Canais (canal com não lidas). Ctrl+1..5 trocam de
 * seção (tratado no App). Cada botão tem dica à direita.
 */
import { memo, type ReactNode } from "react";
import { Avatar } from "@/components/Avatar";
import { Tooltip } from "@/components/Tooltip";
import {
  IconArchive,
  IconCall,
  IconChannel,
  IconChats,
  IconCommunities,
  IconMedia,
  IconSettings,
  IconStatus,
  type IconComponent,
} from "@/icons";
import { cn } from "@/lib/cn";
import { formatUnread } from "@/lib/format";
import { countUnread, useChats } from "@/stores/chats";
import { useConnection } from "@/stores/connection";
import { useProfile } from "@/stores/profile";
import { useUi, type RailSection } from "@/stores/ui";

/** Como o ícone fica quando ligado: preenchido (com os traços internos "vazados") ou só mais grosso. */
type FillMode = "cut" | "cut-last" | "fill" | "bold";

interface Item {
  section: RailSection;
  label: string;
  icon: IconComponent;
  fill: FillMode;
  shortcut?: string;
}

const TOP: Item[] = [
  { section: "chats", label: "Conversas", icon: IconChats, fill: "cut", shortcut: "Ctrl+1" },
  { section: "calls", label: "Ligações", icon: IconCall, fill: "fill", shortcut: "Ctrl+2" },
  { section: "status", label: "Status", icon: IconStatus, fill: "bold", shortcut: "Ctrl+3" },
  { section: "channels", label: "Canais", icon: IconChannel, fill: "cut-last", shortcut: "Ctrl+4" },
  { section: "communities", label: "Comunidades", icon: IconCommunities, fill: "fill", shortcut: "Ctrl+5" },
];

function RailButton({
  label,
  hint,
  on,
  fill,
  onClick,
  children,
  badge,
}: {
  label: string;
  hint?: string;
  on: boolean;
  fill: FillMode;
  onClick: () => void;
  children: ReactNode;
  badge?: ReactNode;
}) {
  return (
    <Tooltip content={hint ? `${label}  ·  ${hint}` : label} side="right" delay={450}>
      <button
        type="button"
        aria-label={label}
        aria-current={on ? "page" : undefined}
        data-fill={fill}
        onClick={onClick}
        className={cn(
          "fz-rail-btn relative flex h-10 w-10 items-center justify-center rounded-full transition-colors",
          on ? "bg-rail-on text-fg" : "text-rail-icon hover:bg-row-hover hover:text-fg",
        )}
      >
        {children}
        {badge}
      </button>
    </Tooltip>
  );
}

const Dot = () => <span className="pointer-events-none absolute top-[5px] right-[4px] h-[7px] w-[7px] rounded-full bg-fab" aria-hidden />;

function ChatsBadge() {
  // Selo numérico em Conversas: só muda quando o total muda (seletor devolve número).
  const n = useChats((s) => countUnread(s.chats, Math.floor(Date.now() / 60_000) * 60));
  if (!n) return null;
  return (
    <span className="pointer-events-none absolute -top-0.5 -right-1 flex h-[18px] min-w-[18px] items-center justify-center rounded-full bg-fab px-1 text-[11px] leading-none font-semibold text-on-fab tabular-nums">
      {formatUnread(n)}
    </span>
  );
}

function ProfileButton({ on }: { on: boolean }) {
  const profile = useProfile((s) => s.profile);
  const account = useConnection((s) => s.account);
  const name = profile?.pushName || account?.pushName || "Perfil";
  const jid = profile?.jid ?? account?.jid ?? "eu";
  return (
    <Tooltip content="Perfil" side="right" delay={450}>
      <button
        type="button"
        aria-label="Perfil"
        aria-current={on ? "page" : undefined}
        onClick={() => useUi.getState().setSection("profile")}
        className={cn("flex h-10 w-10 items-center justify-center rounded-full transition-colors", on ? "bg-rail-on" : "hover:bg-row-hover")}
      >
        <Avatar jid={jid} name={name} url={profile?.avatarUrl ?? null} size={24} />
      </button>
    </Tooltip>
  );
}

export const Rail = memo(function Rail() {
  const section = useUi((s) => s.section);
  const mediaOpen = useUi((s) => s.mediaOpen);
  const statusUnseen = useProfile((s) => s.statusUnseen);
  const channelsUnread = useChats((s) => s.chats.some((c) => c.kind === "newsletter" && c.unread > 0));
  const go = (s: RailSection) => useUi.getState().setSection(s);
  const at = (s: RailSection) => !mediaOpen && section === s;

  const icon = (it: Item) => <it.icon size={24} strokeWidth={it.fill === "bold" && at(it.section) ? 2.25 : 1.75} />;

  return (
    <nav aria-label="Seções" className="flex w-[var(--rail-w)] shrink-0 flex-col items-start pt-[10px] pb-[11px] pl-2">
      <div className="flex flex-col gap-1">
        {TOP.map((it) => (
          <RailButton
            key={it.section}
            label={it.label}
            hint={it.shortcut}
            on={at(it.section)}
            fill={it.fill}
            onClick={() => go(it.section)}
            badge={it.section === "chats" ? <ChatsBadge /> : (it.section === "status" && statusUnseen) || (it.section === "channels" && channelsUnread) ? <Dot /> : null}
          >
            {icon(it)}
          </RailButton>
        ))}
      </div>
      <div className="my-3 h-px w-10 bg-shell-border" role="separator" />
      <RailButton label="Arquivadas" on={at("archived")} fill="cut-last" onClick={() => go("archived")}>
        <IconArchive size={24} />
      </RailButton>
      <div className="flex-1" />
      <div className="flex flex-col gap-1">
        <RailButton label="Mídia" on={mediaOpen} fill="bold" onClick={() => useUi.getState().setMediaOpen(!mediaOpen)}>
          <IconMedia size={24} strokeWidth={mediaOpen ? 2.25 : 1.75} />
        </RailButton>
        <RailButton label="Configurações" hint="Ctrl+," on={at("settings")} fill="bold" onClick={() => go("settings")}>
          <IconSettings size={24} strokeWidth={at("settings") ? 2.25 : 1.75} />
        </RailButton>
        <ProfileButton on={at("profile")} />
      </div>
    </nav>
  );
});
