/**
 * "Papel de parede…" de uma conversa (menu ⋮ do cabeçalho). Mesmo editor das Configurações,
 * aplicado só àquela conversa e nos dois temas; "Usar o padrão" remove o fundo próprio.
 *
 * Aberto por `useUi.getState().setWallpaperJid(jid)`; montado uma vez pelo `App`.
 */
import { useEffect, useState } from "react";
import { resolveChatBackground } from "@/chat/background";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { IconWallpaper } from "@/icons";
import { phoneFromJid } from "@/lib/format";
import type { Jid } from "@/lib/types";
import { useChats } from "@/stores/chats";
import { useSettings } from "@/stores/settings";
import { useTheme } from "@/stores/theme";
import { useUi } from "@/stores/ui";
import { BackgroundEditor } from "./BackgroundEditor";

export function ChatWallpaperDialog() {
  const jid = useUi((s) => s.wallpaperJid);
  // Mantém a última conversa durante a animação de saída.
  const [shown, setShown] = useState<Jid | null>(jid);
  useEffect(() => {
    if (jid) setShown(jid);
  }, [jid]);
  const close = () => useUi.getState().setWallpaperJid(null);
  return (
    <Modal
      open={!!jid}
      onClose={close}
      icon={IconWallpaper}
      title="Papel de parede"
      description={shown ? <WallpaperSubtitle jid={shown} /> : null}
      width={640}
    >
      {shown && <WallpaperBody key={shown} jid={shown} onDone={close} />}
    </Modal>
  );
}

function WallpaperSubtitle({ jid }: { jid: Jid }) {
  const name = useChats((s) => s.byJid.get(jid)?.displayName) || phoneFromJid(jid) || jid;
  return (
    <>
      Só para <strong className="font-medium text-fg">{name}</strong>, nos dois temas.
    </>
  );
}

function WallpaperBody({ jid, onDone }: { jid: Jid; onDone: () => void }) {
  const theme = useTheme((s) => s.resolved);
  const own = useSettings((s) => s.settings.chatBackgroundOverrides[jid]);
  const settings = useSettings((s) => s.settings);
  const set = useSettings((s) => s.setChatBackground);
  const value = own ?? resolveChatBackground(settings, null, theme);
  const name = useChats((s) => s.byJid.get(jid)?.displayName) || phoneFromJid(jid) || undefined;
  const direct = jid.endsWith("@s.whatsapp.net");

  return (
    <BackgroundEditor
      value={value}
      theme={theme}
      veilLabel={theme === "dark" ? "Escurecer" : "Clarear"}
      previewName={name}
      previewSubtitle={direct ? "online" : null}
      onChange={(bg, opts) => void set({ jid }, bg, opts)}
      actions={
        <>
          <Button size="sm" variant="ghost" disabled={!own} onClick={() => void set({ jid }, null)} title="Volta a seguir o fundo das Configurações">
            Usar o padrão
          </Button>
          <div className="flex-1" />
          <Button size="sm" variant="primary" onClick={onDone} data-autofocus>
            Concluído
          </Button>
        </>
      }
    />
  );
}
