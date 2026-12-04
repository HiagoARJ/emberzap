// Arquivos locais das seções Status/Canais, sem dependência do IPC (o simulador importa daqui).

const localUrls = new Map<string, string>();

/** Guarda a URL de prévia de um caminho gravado por `saveTemp` (o simulador usa para exibir). */
export function rememberLocalUrl(path: string, url: string): void {
  localUrls.set(path, url);
}

export function localUrlOf(path: string): string | null {
  return localUrls.get(path) ?? null;
}

export const IMAGE_EXT = ["jpg", "jpeg", "png", "webp", "gif", "bmp", "svg"];
export const VIDEO_EXT = ["mp4", "webm", "mov", "m4v", "mkv"];

export function mediaKindOf(name: string): "image" | "video" | null {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  if (IMAGE_EXT.includes(ext)) return "image";
  if (VIDEO_EXT.includes(ext)) return "video";
  return null;
}
