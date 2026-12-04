// Chegada de anexos: diálogo nativo (app), `<input type=file>`, colar e arrastar (navegador e
// app). Arquivo que só existe na memória do WebView vira arquivo temporário: no app em bytes
// crus (`saveTempRaw`), no navegador em base64 pelo `saveTemp` simulado.
import { toast } from "sonner";
import { errorMessage, saveTempRaw } from "@/lib/ipc";
import type { MediaKind } from "@/lib/types";
import { backend } from "./backend";
import { kindForName } from "./messages";
import { addAttachments, type Attachment } from "./store";

export type PickKind = "media" | "document" | "sticker";

const IMAGE_EXT = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "heic"];
const VIDEO_EXT = ["mp4", "mov", "m4v", "3gp", "mkv", "webm", "avi"];

export const ACCEPT: Record<PickKind, string> = {
  media: "image/*,video/*",
  document: "",
  sticker: "image/webp,image/png",
};

let seq = 0;
const newId = () => `att-${Date.now().toString(36)}-${++seq}`;

const baseName = (path: string) => path.split(/[\\/]/).pop() || path;

function kindFor(name: string, pick: PickKind | null): MediaKind {
  if (pick === "document") return "document";
  if (pick === "sticker") return "sticker";
  return kindForName(name);
}

async function previewFor(path: string, kind: MediaKind): Promise<string | null> {
  if (!backend.native || (kind !== "image" && kind !== "video" && kind !== "sticker")) return null;
  try {
    const { convertFileSrc } = await import("@tauri-apps/api/core");
    return convertFileSrc(path);
  } catch {
    return null;
  }
}

/** Caminhos já no disco (diálogo nativo). */
export async function attachPaths(paths: string[], pick: PickKind | null = null): Promise<void> {
  const list: Attachment[] = [];
  for (const path of paths) {
    const name = baseName(path);
    const kind = kindFor(name, pick);
    list.push({ id: newId(), path, name, size: null, kind, previewUrl: await previewFor(path, kind), caption: "" });
  }
  addAttachments(list);
}

function readBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      resolve(url.slice(url.indexOf(",") + 1));
    };
    reader.onerror = () => reject(reader.error ?? new Error("falha ao ler o arquivo"));
    reader.readAsDataURL(file);
  });
}

async function saveTemp(name: string, file: File): Promise<string> {
  if (backend.native) return saveTempRaw(name, file);
  return backend.api.saveTemp(name, await readBase64(file));
}

function nameForBlob(file: File): string {
  if (file.name && file.name !== "image.png") return file.name;
  const ext = file.type.split("/")[1]?.replace("jpeg", "jpg") || "png";
  const d = new Date();
  const stamp = `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, "0")}${String(d.getDate()).padStart(2, "0")}-${String(d.getHours()).padStart(2, "0")}${String(d.getMinutes()).padStart(2, "0")}${String(d.getSeconds()).padStart(2, "0")}`;
  return `imagem-colada-${stamp}.${ext}`;
}

/** Arquivos vindos do WebView (colar, arrastar, `<input>`): grava cada um em temporário. */
export async function attachFiles(files: File[], pick: PickKind | null = null): Promise<void> {
  if (!files.length) return;
  const list: Attachment[] = [];
  for (const file of files) {
    const name = nameForBlob(file);
    try {
      const path = await saveTemp(name, file);
      const kind = kindFor(name, pick);
      const previewUrl = /^(image|video)\//.test(file.type) ? URL.createObjectURL(file) : null;
      list.push({ id: newId(), path, name, size: file.size, kind, previewUrl, caption: "" });
    } catch (e) {
      toast.error(`Não deu para anexar ${name}`, { description: errorMessage(e) });
    }
  }
  addAttachments(list);
}

/** Diálogo nativo do app. Devolve `false` quando não há diálogo nativo (navegador). */
export async function pickNative(pick: PickKind): Promise<boolean> {
  if (!backend.native) return false;
  try {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const filters =
      pick === "media"
        ? [{ name: "Fotos e vídeos", extensions: [...IMAGE_EXT, ...VIDEO_EXT] }]
        : pick === "sticker"
          ? [{ name: "Figurinhas", extensions: ["webp", "png"] }]
          : undefined;
    const title = pick === "media" ? "Fotos e vídeos" : pick === "sticker" ? "Figurinha" : "Documento";
    const picked = await open({ multiple: pick !== "sticker", directory: false, title, filters });
    const paths = picked == null ? [] : Array.isArray(picked) ? picked : [picked];
    await attachPaths(paths, pick);
  } catch (e) {
    toast.error("Não deu para abrir o seletor de arquivos", { description: errorMessage(e) });
  }
  return true;
}
