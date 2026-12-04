/**
 * Porta das seções Status e Canais para o backend.
 *
 * Por padrão é o `api`/`onBackendEvent` de `lib/ipc` (Tauri no app; `mock.ts` no navegador).
 * O laboratório (`status/lab.tsx`) troca por um invocador local com `installSectionBackend(
 * backendFromInvoker(invoke, listen))`, para funcionar antes de a casca ligar os simuladores.
 *
 *   section().api.listStatuses()
 *   section().onEvent((e) => …)            // devolve Promise<() => void>
 *   await pickMedia("image-video")         // diálogo de arquivo → { path, url, name, kind } | null
 */
import { api, isTauri, onBackendEvent, type Api, type Invoker } from "@/lib/ipc";
import type { BackendEvent } from "@/lib/types";
import { IMAGE_EXT, mediaKindOf, rememberLocalUrl, VIDEO_EXT } from "./files";

export { localUrlOf, mediaKindOf, rememberLocalUrl } from "./files";

export type SectionApi = Pick<
  Api,
  | "listStatuses"
  | "listSavedStatuses"
  | "markStatusViewed"
  | "postTextStatus"
  | "postMediaStatus"
  | "deleteStatus"
  | "muteStatus"
  | "saveStatus"
  | "replyStatus"
  | "reactStatus"
  | "channelInfo"
  | "searchChannels"
  | "recommendedChannels"
  | "followChannel"
  | "unfollowChannel"
  | "channelFromLink"
  | "createChannel"
  | "getProfile"
  | "listChats"
  | "setMuted"
  | "saveTemp"
  | "downloadMedia"
  | "revealPath"
>;

export interface SectionBackend {
  api: SectionApi;
  onEvent: (handler: (e: BackendEvent) => void) => Promise<() => void>;
}

let current: SectionBackend = { api, onEvent: onBackendEvent };

export function section(): SectionBackend {
  return current;
}

export function installSectionBackend(b: SectionBackend): void {
  current = b;
}

/** Monta a porta a partir de um invocador cru (mesmos nomes e argumentos do `lib/ipc`). */
export function backendFromInvoker(
  invoke: Invoker,
  listen: (handler: (e: BackendEvent) => void) => Promise<() => void>,
): SectionBackend {
  const c = <T>(cmd: string, args?: Record<string, unknown>) => invoke<T>(cmd, args);
  const a: SectionApi = {
    listStatuses: () => c("list_statuses"),
    listSavedStatuses: () => c("list_saved_statuses"),
    markStatusViewed: (key) => c("mark_status_viewed", { key }),
    postTextStatus: (text, backgroundColor, font) => c("post_text_status", { text, backgroundColor, font }),
    postMediaStatus: (path, caption) => c("post_media_status", { path, caption }),
    deleteStatus: (key) => c("delete_status", { key }),
    muteStatus: (jid, muted) => c("mute_status", { jid, muted }),
    saveStatus: (key, saved) => c("save_status", { key, saved }),
    replyStatus: (key, text) => c("reply_status", { key, text }),
    reactStatus: (key, emoji) => c("react_status", { key, emoji }),
    channelInfo: (jid) => c("channel_info", { jid }),
    searchChannels: (query) => c("search_channels", { query }),
    recommendedChannels: () => c("recommended_channels"),
    followChannel: (jid) => c("follow_channel", { jid }),
    unfollowChannel: (jid) => c("unfollow_channel", { jid }),
    channelFromLink: (link) => c("channel_from_link", { link }),
    createChannel: (name, description, picturePath) => c("create_channel", { name, description, picturePath }),
    getProfile: () => c("get_profile"),
    listChats: () => c("list_chats"),
    setMuted: (chat, untilSecs) => c("set_muted", { chat, untilSecs }),
    saveTemp: (fileName, bytesBase64) => c("save_temp", { fileName, bytesBase64 }),
    downloadMedia: (key) => c("download_media", { key }),
    revealPath: (path) => c("reveal_path", { path }),
  };
  return { api: a, onEvent: listen };
}

export interface PickedFile {
  path: string;
  /** URL carregável para a prévia. */
  url: string;
  name: string;
  kind: "image" | "video";
}

function readBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => {
      const s = String(r.result ?? "");
      resolve(s.slice(s.indexOf(",") + 1));
    };
    r.onerror = () => reject(r.error ?? new Error("Não foi possível ler o arquivo."));
    r.readAsDataURL(file);
  });
}

function browserPick(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.style.display = "none";
    let done = false;
    const finish = (f: File | null) => {
      if (done) return;
      done = true;
      input.remove();
      resolve(f);
    };
    input.addEventListener("change", () => finish(input.files?.[0] ?? null));
    input.addEventListener("cancel", () => finish(null));
    document.body.appendChild(input);
    input.click();
  });
}

/**
 * Diálogo de arquivo: `@tauri-apps/plugin-dialog` no app; `<input type=file>` + `saveTemp` no
 * navegador. `which` limita a imagens ou a imagens e vídeos.
 */
export async function pickMedia(which: "image" | "image-video"): Promise<PickedFile | null> {
  const exts = which === "image" ? IMAGE_EXT : [...IMAGE_EXT, ...VIDEO_EXT];
  if (isTauri) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const chosen = await open({
      multiple: false,
      directory: false,
      filters: [{ name: which === "image" ? "Imagens" : "Fotos e vídeos", extensions: exts }],
    });
    if (typeof chosen !== "string") return null;
    const { convertFileSrc } = await import("@tauri-apps/api/core");
    const name = chosen.split(/[\\/]/).pop() ?? chosen;
    return { path: chosen, url: convertFileSrc(chosen), name, kind: mediaKindOf(name) ?? "image" };
  }
  const file = await browserPick(which === "image" ? "image/*" : "image/*,video/*");
  if (!file) return null;
  const kind = file.type.startsWith("video/") ? "video" : mediaKindOf(file.name) ?? "image";
  const path = await section().api.saveTemp(file.name, await readBase64(file));
  const url = URL.createObjectURL(file);
  rememberLocalUrl(path, url);
  return { path, url, name: file.name, kind };
}
