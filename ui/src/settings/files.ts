/**
 * Escolher uma imagem do disco para a personalização.
 *
 *   const path = await pickImage("Escolher papel de parede");   // null = cancelou
 *   const file = await api.importBackground(path);
 *
 * No app: diálogo nativo (`@tauri-apps/plugin-dialog`) e o caminho real. No navegador: `<input
 * type=file>` e o arquivo vira temporário pelo `saveTemp` (o backend simulado guarda o data URL).
 */
import { api, isTauri } from "@/lib/ipc";

export const IMAGE_EXTENSIONS = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
export const ICON_EXTENSIONS = ["png", "ico", "jpg", "jpeg", "webp", "bmp"];

function chooseFile(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.style.display = "none";
    let settled = false;
    const done = (f: File | null) => {
      if (settled) return;
      settled = true;
      input.remove();
      resolve(f);
    };
    input.addEventListener("change", () => done(input.files?.[0] ?? null));
    input.addEventListener("cancel", () => done(null));
    document.body.appendChild(input);
    input.click();
  });
}

function readBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const url = String(reader.result);
      resolve(url.slice(url.indexOf(",") + 1));
    };
    reader.onerror = () => reject(reader.error ?? new Error("Não deu para ler o arquivo."));
    reader.readAsDataURL(file);
  });
}

/** Caminho no disco da imagem escolhida, ou `null` se o usuário cancelou. */
export async function pickImage(title: string, extensions: string[] = IMAGE_EXTENSIONS): Promise<string | null> {
  if (isTauri) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ title, multiple: false, directory: false, filters: [{ name: "Imagens", extensions }] });
    return typeof picked === "string" ? picked : null;
  }
  const file = await chooseFile(extensions.map((e) => `.${e}`).join(","));
  if (!file) return null;
  if (file.size > 25 * 1024 * 1024) throw new Error("A imagem é grande demais (máximo de 25 MB).");
  return api.saveTemp(file.name || "imagem.png", await readBase64(file));
}

/** Fonte (.ttf/.otf/.ttc/.woff/.woff2) para os emojis; `null` = cancelou. */
export async function pickFont(title: string): Promise<string | null> {
  const extensions = ["ttf", "otf", "ttc", "woff", "woff2"];
  if (isTauri) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ title, multiple: false, directory: false, filters: [{ name: "Fontes", extensions }] });
    return typeof picked === "string" ? picked : null;
  }
  const file = await chooseFile(extensions.map((e) => `.${e}`).join(","));
  if (!file) return null;
  return api.saveTemp(file.name || "emoji.ttf", await readBase64(file));
}

/** Qualquer arquivo (ex.: "Enviar documento" da tela vazia); `null` = cancelou. */
export async function pickFile(title: string): Promise<string | null> {
  if (isTauri) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const picked = await open({ title, multiple: false, directory: false });
    return typeof picked === "string" ? picked : null;
  }
  const file = await chooseFile("*/*");
  if (!file) return null;
  if (file.size > 100 * 1024 * 1024) throw new Error("O arquivo é grande demais (máximo de 100 MB).");
  return api.saveTemp(file.name || "arquivo", await readBase64(file));
}
