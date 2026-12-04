// Confirmação de "Limpar conversa" / "Apagar conversa" (menu de contexto da lista).
import { useEffect, useState } from "react";
import { ConfirmModal } from "@/components/Modal";
import { IconClearChat, IconDelete } from "@/icons";
import { phoneFromJid } from "@/lib/format";
import { chatActions } from "@/stores/chatActions";
import { useChats } from "@/stores/chats";
import { useUi, type ChatConfirm } from "@/stores/ui";

export function ChatConfirmDialog() {
  const confirm = useUi((s) => s.confirm);
  // Mantém o conteúdo durante a animação de saída.
  const [shown, setShown] = useState<ChatConfirm>(confirm);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (confirm) setShown(confirm);
  }, [confirm]);
  const name = useChats((s) => (shown ? s.byJid.get(shown.jid)?.displayName : null)) || (shown ? phoneFromJid(shown.jid) : null) || "esta conversa";
  const close = () => useUi.getState().setConfirm(null);
  const clear = shown?.kind === "clear";

  const run = async () => {
    if (!shown) return;
    setBusy(true);
    try {
      await (clear ? chatActions.clear(shown.jid) : chatActions.remove(shown.jid));
      close();
    } finally {
      setBusy(false);
    }
  };

  return (
    <ConfirmModal
      open={!!confirm}
      onClose={close}
      onConfirm={() => void run()}
      icon={clear ? IconClearChat : IconDelete}
      danger
      loading={busy}
      title={clear ? `Limpar a conversa com ${name}?` : `Apagar a conversa com ${name}?`}
      description={
        clear
          ? "As mensagens somem deste computador e dos seus aparelhos conectados. A conversa continua na lista."
          : "A conversa e as mensagens somem deste computador e dos seus aparelhos conectados. Ninguém mais é afetado."
      }
      confirmLabel={clear ? "Limpar conversa" : "Apagar conversa"}
    />
  );
}
