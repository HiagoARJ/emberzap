// Ponto único por onde a seção de ligações fala com o backend. No app é o `ipc.ts`; o laboratório
// (`lab.tsx`) troca por uma simulação própria (`mock-calls.ts`) antes de montar, sem depender do
// backend simulado da casca (`lib/mock.ts`) já ter os comandos de ligação.
import { api, onBackendEvent } from "@/lib/ipc";

export type CallsApi = Pick<
  typeof api,
  "listCalls" | "activeCall" | "startCall" | "acceptCall" | "rejectCall" | "endCall" | "setCallMuted" | "clearCallLog" | "listContacts" | "listAudioDevices"
>;

export interface CallsBackend {
  api: CallsApi;
  onBackendEvent: typeof onBackendEvent;
}

export const backend: CallsBackend = { api, onBackendEvent };

export function installCallsBackend(replacement: Partial<CallsBackend>): void {
  Object.assign(backend, replacement);
}
