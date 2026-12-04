import { useState } from "react";
import { ConfirmModal } from "@/components/Modal";
import { IconLogout } from "@/icons";
import { api } from "@/lib/ipc";
import { reportError } from "@/stores/notify";
import { useUi } from "@/stores/ui";

export function LogoutDialog() {
  const open = useUi((s) => s.logoutOpen);
  const setOpen = useUi((s) => s.setLogoutOpen);
  const [busy, setBusy] = useState(false);

  const confirm = async () => {
    setBusy(true);
    try {
      await api.logout();
      useUi.getState().closeChat();
      setOpen(false);
    } catch (e) {
      reportError("logout", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <ConfirmModal
      open={open}
      onClose={() => setOpen(false)}
      onConfirm={() => void confirm()}
      title="Sair da conta?"
      description="Este computador deixa de ser um dispositivo conectado à sua conta. As conversas continuam no seu celular."
      confirmLabel="Sair"
      danger
      icon={IconLogout}
      loading={busy}
    />
  );
}
