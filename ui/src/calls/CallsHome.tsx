/**
 * Área da direita da seção Ligações. Sem linha escolhida: cartão de boas-vindas com a ilustração e
 * os atalhos (só "Iniciar ligação" funciona hoje). Com linha escolhida no `CallsPanel`: detalhes
 * daquele contato (ligações do grupo, Ligar, Conversar).
 *
 *   <CallsHome />
 */
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState } from "react";
import { Avatar } from "@/components/Avatar";
import { Button, IconButton } from "@/components/Button";
import { viewSwap } from "@/components/motion";
import { IconCall, IconChats, IconClose, IconEvent, IconLink, IconPhoneDevice, IconStar, IconStarFilled, IconVideoCall, type IconComponent } from "@/icons";
import { cn } from "@/lib/cn";
import { formatClock, formatDayLabel, phoneFromJid } from "@/lib/format";
import { useSettings } from "@/stores/settings";
import { CallsIllustration } from "./Illustration";
import { callKind, callLabel, outcomeText, type CallGroup } from "./logic";
import { placeCall, setFavorite, useCallsStore } from "./store";
import { CallKindIcon, ContactPicker, PhonePlus, Unavailable } from "./ui";

export function CallsHome() {
  const selected = useCallsStore((s) => s.selected);
  const group = useCallsStore((s) => (s.selected ? (s.groups.find((g) => g.id === s.selected) ?? null) : null));

  // Esc fecha os detalhes (se nenhum diálogo estiver por cima).
  useEffect(() => {
    if (!selected) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector('[aria-modal="true"]')) return;
      useCallsStore.getState().select(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selected]);

  return (
    <div className="relative flex h-full min-h-0 w-full min-w-0 flex-col bg-chat">
      <AnimatePresence mode="wait" initial={false}>
        <motion.div
          key={group ? `d-${group.peer}` : "home"}
          className="flex min-h-0 flex-1 flex-col"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={viewSwap}
        >
          {group ? <CallDetails group={group} /> : <Welcome />}
        </motion.div>
      </AnimatePresence>
    </div>
  );
}

function RoundAction({ icon: Icon, custom, label, onClick, available }: { icon?: IconComponent; custom?: React.ReactNode; label: string; onClick?: () => void; available: boolean }) {
  const circle = "flex h-[58px] w-[58px] items-center justify-center rounded-full transition-[filter,background-color]";
  const body = (
    <>
      {custom ?? (Icon && <Icon size={23} />)}
    </>
  );
  return (
    <div className="flex w-[96px] flex-col items-center gap-2">
      {available ? (
        <button type="button" aria-label={label} onClick={onClick} className={cn(circle, "cursor-pointer bg-accent text-on-accent shadow-[0_8px_22px_-12px_var(--accent)] hover:brightness-110 active:scale-95")}>
          {body}
        </button>
      ) : (
        <Unavailable>
          {(p) => (
            <button type="button" aria-label={label} {...p} className={cn(circle, "cursor-not-allowed bg-surface-hover text-muted opacity-60")}>
              {body}
            </button>
          )}
        </Unavailable>
      )}
      <span className={cn("text-center text-[12.5px] leading-tight", available ? "text-fg" : "text-muted")}>{label}</span>
    </div>
  );
}

function Welcome() {
  const [picker, setPicker] = useState(false);
  return (
    <div className="flex min-h-0 flex-1 items-center justify-center overflow-y-auto p-6">
      <div className="flex w-full max-w-[490px] flex-col items-center rounded-[22px] border border-divider bg-panel px-8 pt-9 pb-8 text-center shadow-[0_18px_48px_-30px_rgb(0_0_0/0.6)]">
        <CallsIllustration width={232} />
        <h2 className="mt-5 text-[22px] font-semibold tracking-[-0.2px] text-fg">Ligações de voz e vídeo</h2>
        <p className="mt-2 max-w-[380px] text-[14px] leading-relaxed text-muted">
          Ligações de voz com seus contatos direto do computador (experimental). Vídeo ainda não é suportado.
        </p>
        <div className="mt-7 flex flex-wrap items-start justify-center gap-x-2 gap-y-4">
          <RoundAction custom={<PhonePlus size={22} />} label="Iniciar ligação" available onClick={() => setPicker(true)} />
          <RoundAction icon={IconLink} label="Novo link de ligação" available={false} />
          <RoundAction icon={IconPhoneDevice} label="Ligar para um telefone" available={false} />
          <RoundAction icon={IconEvent} label="Programar ligação" available={false} />
        </div>
      </div>
      <ContactPicker open={picker} onClose={() => setPicker(false)} title="Nova ligação" actionLabel="Ligar para" actionIcon={IconCall} onPick={(jid) => void placeCall(jid)} />
    </div>
  );
}

function CallDetails({ group }: { group: CallGroup }) {
  const openChat = useCallsStore((s) => s.openChat);
  const placing = useCallsStore((s) => s.placing);
  const fav = useSettings((s) => s.settings.favoriteCallContacts.includes(group.peer));
  const phone = phoneFromJid(group.peer);
  const items = useMemo(() => group.items, [group]);
  // Linha que o backend já entregou agrupada (`count > 1`) não tem os horários individuais.
  const hidden = group.count - items.length;

  return (
    <>
      <div className="flex h-[60px] shrink-0 items-center gap-2 border-b border-divider bg-panel px-4">
        <IconButton icon={IconClose} label="Fechar detalhes" size={36} onClick={() => useCallsStore.getState().select(null)} />
        <h2 className="text-[16px] font-medium text-fg">Informações da ligação</h2>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto flex w-full max-w-[560px] flex-col items-center px-6 pt-10 pb-10">
          <Avatar jid={group.peer} name={group.peerName} url={group.avatarUrl} size={128} />
          <h3 className="selectable mt-4 max-w-full truncate text-[24px] font-semibold text-fg">{group.peerName}</h3>
          {phone && phone !== group.peerName && <p className="selectable mt-0.5 text-[14px] text-muted tabular-nums">{phone}</p>}

          <div className="mt-6 flex flex-wrap justify-center gap-2.5">
            <Button variant="primary" icon={IconCall} loading={placing === group.peer} disabled={placing !== null} onClick={() => void placeCall(group.peer)}>
              Ligar
            </Button>
            <Unavailable>
              {(p) => (
                <Button variant="secondary" icon={IconVideoCall} {...p} className="cursor-not-allowed opacity-50">
                  Vídeo
                </Button>
              )}
            </Unavailable>
            <Button variant="secondary" icon={IconChats} disabled={!openChat} onClick={() => openChat?.(group.peer)}>
              Conversar
            </Button>
            <IconButton
              icon={fav ? IconStarFilled : IconStar}
              label={fav ? "Remover dos favoritos" : "Adicionar aos favoritos"}
              size={36}
              tone={fav ? "accent" : "ghost"}
              className="border border-divider"
              onClick={() => void setFavorite(group.peer, !fav)}
            />
          </div>

          <div className="mt-8 w-full overflow-hidden rounded-2xl border border-divider bg-panel">
            <div className="flex items-center justify-between px-5 pt-4 pb-2">
              <span className="text-[14px] font-medium text-fg">{formatDayLabel(group.timestamp)}</span>
              <span className="text-[12.5px] text-muted">{group.video ? "Ligações de vídeo" : "Ligações de voz"}</span>
            </div>
            <ul className="pb-2">
              {items.map((e) => {
                const kind = callKind(e);
                return (
                  <li key={e.id} className="flex items-center gap-3 px-5 py-2.5">
                    <span className={cn("flex h-9 w-9 shrink-0 items-center justify-center rounded-full", kind === "missed" ? "bg-danger/12 text-danger" : "bg-surface text-muted")}>
                      <CallKindIcon kind={kind} video={e.video} size={17} />
                    </span>
                    <span className="flex min-w-0 flex-1 flex-col">
                      <span className={cn("truncate text-[14.5px]", kind === "missed" ? "text-danger" : "text-fg")}>
                        {callLabel(kind)}
                        {e.count > 1 && <span className="tabular-nums"> ({e.count})</span>}
                      </span>
                      <span className="text-[12.5px] text-muted tabular-nums">{formatClock(e.timestamp)}</span>
                    </span>
                    <span className="shrink-0 text-[13px] text-muted tabular-nums">{outcomeText(e)}</span>
                  </li>
                );
              })}
            </ul>
            {hidden > 0 && <p className="border-t border-divider px-5 py-2.5 text-[12.5px] text-muted">Inclui {hidden === 1 ? "mais 1 ligação" : `mais ${hidden} ligações`} no mesmo período.</p>}
          </div>
        </div>
      </div>
    </>
  );
}
