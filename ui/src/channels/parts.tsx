// Peças compartilhadas da seção Canais: linha de canal do diretório, selo de verificado,
// botão "Seguir" e o diálogo de detalhes de um canal.
import { memo, useState } from "react";
import { toast } from "sonner";
import { Avatar } from "@/components/Avatar";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { Spinner } from "@/components/Spinner";
import { IconCheck, IconVerified } from "@/icons";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/ipc";
import type { ChannelInfo, Jid } from "@/lib/types";
import { section } from "@/status/backend";
import { formatFollowers } from "@/status/format";
import { create } from "zustand";

/** Estado do "Seguir" por canal, compartilhado entre lista, busca e diálogos. */
type FollowState = "pending" | "done";
export const useFollowState = create<Record<Jid, FollowState>>(() => ({}));

export async function follow(info: ChannelInfo): Promise<boolean> {
  useFollowState.setState({ [info.jid]: "pending" });
  try {
    await section().api.followChannel(info.jid);
    useFollowState.setState({ [info.jid]: "done" });
    toast.success(`Você está seguindo ${info.name}`);
    return true;
  } catch (e) {
    useFollowState.setState((s) => {
      const n = { ...s };
      delete n[info.jid];
      return n;
    }, true);
    toast.error("Não foi possível seguir", { description: errorMessage(e) });
    return false;
  }
}

export function Verified({ size = 16 }: { size?: number }) {
  return (
    <span className="inline-flex shrink-0 text-[#1d9bf0]" title="Canal verificado" aria-label="verificado">
      <IconVerified size={size} fill="currentColor" stroke="var(--panel)" strokeWidth={2} />
    </span>
  );
}

export function FollowButton({ info, followed }: { info: ChannelInfo; followed: boolean }) {
  const state = useFollowState((s) => s[info.jid]);
  const done = followed || state === "done" || info.role !== "guest";
  if (done)
    return (
      <span className="inline-flex h-8 shrink-0 items-center gap-1 px-2 text-[13.5px] text-muted">
        <IconCheck size={15} /> Seguindo
      </span>
    );
  return (
    <button
      type="button"
      className="fz-ch-follow inline-flex h-8 shrink-0 items-center gap-1.5 rounded-full px-4 text-[14px] font-medium transition-[filter] disabled:opacity-60"
      disabled={state === "pending"}
      onClick={(e) => {
        e.stopPropagation();
        void follow(info);
      }}
    >
      {state === "pending" && <Spinner size={13} />}
      Seguir
    </button>
  );
}

export const DirectoryRow = memo(function DirectoryRow({ info, followed, onOpen }: { info: ChannelInfo; followed: boolean; onOpen: (info: ChannelInfo) => void }) {
  return (
    <div
      role="listitem"
      tabIndex={0}
      onClick={() => onOpen(info)}
      onKeyDown={(e) => {
        if (e.key === "Enter") onOpen(info);
      }}
      className="mx-2 flex h-[68px] cursor-pointer items-center gap-3 rounded-xl px-2.5 transition-colors outline-none hover:bg-surface-hover focus-visible:bg-surface-hover"
    >
      <Avatar jid={info.jid} name={info.name} url={info.avatarUrl} kind="newsletter" size={46} />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-1">
          <span className="truncate text-[15.5px] text-fg">{info.name}</span>
          {info.verified && <Verified size={15} />}
        </div>
        <div className="truncate text-[13px] text-muted">{formatFollowers(info.subscribers)}</div>
      </div>
      <FollowButton info={info} followed={followed} />
    </div>
  );
});

/** Detalhes de um canal ainda não seguido (diretório, link colado). */
export function ChannelInfoModal({
  info,
  followed,
  onClose,
  onOpenChat,
}: {
  info: ChannelInfo | null;
  followed: boolean;
  onClose: () => void;
  onOpenChat: (jid: Jid) => void;
}) {
  const state = useFollowState((s) => (info ? s[info.jid] : undefined));
  const [busy, setBusy] = useState(false);
  const isFollowing = !!info && (followed || state === "done" || info.role !== "guest");
  return (
    <Modal
      open={!!info}
      onClose={onClose}
      width={420}
      footer={
        info && (
          <>
            <Button variant="secondary" onClick={onClose}>
              Fechar
            </Button>
            {isFollowing ? (
              <Button
                variant="primary"
                onClick={() => {
                  onClose();
                  onOpenChat(info.jid);
                }}
              >
                Abrir canal
              </Button>
            ) : (
              <Button
                variant="primary"
                loading={busy || state === "pending"}
                onClick={async () => {
                  setBusy(true);
                  const ok = await follow(info);
                  setBusy(false);
                  if (ok) {
                    onClose();
                    onOpenChat(info.jid);
                  }
                }}
              >
                Seguir
              </Button>
            )}
          </>
        )
      }
    >
      {info && (
        <div className="flex flex-col items-center pt-6 text-center">
          <Avatar jid={info.jid} name={info.name} url={info.avatarUrl} kind="newsletter" size={96} />
          <div className="mt-4 flex items-center gap-1.5">
            <h2 className="text-[20px] font-semibold text-fg">{info.name}</h2>
            {info.verified && <Verified size={19} />}
          </div>
          <div className="mt-1 text-[13.5px] text-muted">Canal · {formatFollowers(info.subscribers)}</div>
          {info.description && <p className={cn("selectable mt-4 text-[14px] leading-relaxed whitespace-pre-wrap text-fg/85")}>{info.description}</p>}
        </div>
      )}
    </Modal>
  );
}
