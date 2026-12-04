// Ponto único por onde o painel da conversa fala com o backend. No app é o `ipc.ts`; a página de
// laboratório (`lab.tsx`) troca por uma simulação própria antes de montar, sem depender do
// backend simulado da casca (`lib/mock.ts`) estar pronto ou cobrir voz e áudio.
import { api, isTauri, onAudioEvent, onBackendEvent } from "@/lib/ipc";

export interface ChatBackend {
  api: typeof api;
  onBackendEvent: typeof onBackendEvent;
  onAudioEvent: typeof onAudioEvent;
  /** Há diálogo nativo de arquivos e caminhos reais no disco. */
  native: boolean;
}

export const backend: ChatBackend = { api, onBackendEvent, onAudioEvent, native: isTauri };

export function installBackend(replacement: Partial<ChatBackend>): void {
  Object.assign(backend, replacement);
}
