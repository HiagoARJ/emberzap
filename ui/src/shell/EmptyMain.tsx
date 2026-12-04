/**
 * Área da direita sem conversa aberta, no modelo do WhatsApp Desktop: fundo liso e, no centro,
 * uma fileira de botões redondos com rótulo embaixo — só ações que o ferrozap tem.
 */
import { memo } from "react";
import { IconDocument, IconNewChat, IconSettings, type IconComponent } from "@/icons";
import { useUi } from "@/stores/ui";

function Action({ icon: Icon, label, onClick }: { icon: IconComponent; label: string; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="group flex w-[129px] flex-col items-center gap-[1px] outline-none">
      <span className="flex h-[60px] w-[60px] items-center justify-center rounded-full bg-rail-on text-fg transition-[filter] group-hover:brightness-125 group-focus-visible:shadow-[0_0_0_2px_var(--accent)] group-active:brightness-110">
        <Icon size={24} strokeWidth={1.75} />
      </span>
      <span className="text-[13px] leading-tight text-fg">{label}</span>
    </button>
  );
}

export const EmptyMain = memo(function EmptyMain() {
  return (
    <div className="flex h-full w-full items-center justify-center" aria-label="Nenhuma conversa aberta">
      <div className="flex pt-[8px]">
        <Action icon={IconNewChat} label="Nova conversa" onClick={() => useUi.getState().setNewChat(true)} />
        <Action icon={IconDocument} label="Enviar documento" onClick={() => useUi.getState().setNewChat(true, "document")} />
        <Action icon={IconSettings} label="Configurações" onClick={() => useUi.getState().openSettings()} />
      </div>
    </div>
  );
});
