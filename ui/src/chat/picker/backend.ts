// Por onde o painel fala com o backend. No app é o `ipc.ts`; o laboratório (`lab.tsx`) troca por
// uma simulação própria antes de montar, sem depender de `lib/mock.ts` já conhecer o painel.
import { api, isTauri, onBackendEvent } from "@/lib/ipc";

export type PickerApi = Pick<
  typeof api,
  | "listPickerMedia"
  | "listStickerPacks"
  | "sendPickerMedia"
  | "setStickerFavorite"
  | "createSticker"
  | "createVideoSticker"
  | "sendMedia"
  | "saveTemp"
  | "prepareStickerSound"
  | "sendSoundSticker"
  | "pickerStickerAudio"
  | "voiceStart"
  | "voiceStopKeep"
  | "audioPlay"
  | "audioStop"
>;

export interface PickerBackend {
  api: PickerApi;
  onBackendEvent: typeof onBackendEvent;
  /** Há diálogo nativo de arquivos e caminhos reais no disco (Tauri). */
  native: boolean;
  /** Troca o "escolher imagem ou vídeo" de "Criar figurinha" (laboratório/testes). */
  pickImage?: () => Promise<{ path: string; preview: string | null; video?: boolean } | null>;
}

export const pickerBackend: PickerBackend = { api, onBackendEvent, native: isTauri };

export function installPickerBackend(replacement: Partial<PickerBackend>): void {
  Object.assign(pickerBackend, replacement);
}
