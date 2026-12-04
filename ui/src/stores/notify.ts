// Erros de comando viram toast; o contexto técnico vai na descrição, em letra menor.
import { toast } from "sonner";
import { errorMessage } from "@/lib/ipc";

const CONTEXTS: Record<string, string> = {
  send_text: "Envio de mensagem",
  send_media: "Envio de arquivo",
  download_media: "Download de mídia",
  mark_read: "Marcar como lida",
  connection: "Conexão",
  sync: "Sincronização",
  pairing: "Pareamento",
  logout: "Sair",
  settings: "Configurações",
  background: "Papel de parede",
  app_icon: "Ícone do programa",
  mark_unread: "Marcar como não lida",
  set_archived: "Arquivar conversa",
  set_muted: "Silenciar conversa",
  set_pinned: "Fixar conversa",
  clear_chat: "Limpar conversa",
  delete_chat: "Apagar conversa",
  profile: "Perfil",
  privacy: "Privacidade",
  blocklist: "Contatos bloqueados",
  audio_devices: "Vídeo e voz",
  gallery: "Mídia",
  chat_lists: "Listas",
};

export function contextLabel(context: string): string {
  return CONTEXTS[context] ?? context;
}

export function reportError(context: string, e: unknown) {
  toast.error(errorMessage(e), { description: contextLabel(context) });
}
