// Ponto único por onde a galeria fala com o backend. No app é o `ipc.ts`; o laboratório
// (`lab.tsx`) troca por uma simulação própria antes de montar, sem depender do `lib/mock.ts`.
import { api, onBackendEvent } from "@/lib/ipc";

export interface GalleryBackend {
  api: Pick<typeof api, "listGallery" | "deleteForMe" | "downloadMedia" | "openPath" | "openUrl" | "revealPath">;
  onBackendEvent: typeof onBackendEvent;
}

export const backend: GalleryBackend = { api, onBackendEvent };

export function installGalleryBackend(replacement: Partial<GalleryBackend>): void {
  Object.assign(backend, replacement);
}
