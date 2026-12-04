/**
 * Cabeçalho dos painéis da esquerda (64 px): título grande à esquerda e ações à direita, ou
 * seta de voltar + título menor nas subtelas (configurações, nova conversa).
 *
 *   <PanelHeader title="Conversas" actions={<…/>} />
 *   <PanelHeader title="Privacidade" onBack={() => …} />
 */
import type { ReactNode } from "react";
import { IconButton } from "@/components/Button";
import { IconBack } from "@/icons";

export function PanelHeader({ title, actions, onBack, backLabel = "Voltar" }: { title: ReactNode; actions?: ReactNode; onBack?: () => void; backLabel?: string }) {
  return (
    <div className="flex h-16 shrink-0 items-center gap-2 pr-5 pl-5">
      {onBack && <IconButton icon={IconBack} label={backLabel} size={40} iconSize={22} onClick={onBack} className="-ml-2.5 text-fg" />}
      <h1 className={onBack ? "min-w-0 flex-1 truncate text-[19px] font-medium text-fg" : "relative -top-[2px] min-w-0 flex-1 truncate text-[22px] font-medium text-fg"}>{title}</h1>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </div>
  );
}

/** Corpo rolável de um painel (configurações, placeholders). */
export function PanelBody({ children, className }: { children: ReactNode; className?: string }) {
  return <div className={`fz-scroll min-h-0 flex-1 overflow-y-auto overscroll-contain ${className ?? ""}`}>{children}</div>;
}
