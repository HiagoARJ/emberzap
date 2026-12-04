// Worker que desenha as folhas de sprites de emoji (uma por seção) longe da thread principal.
// Recebe as listas e o tamanho em px do dispositivo; devolve um ImageBitmap por seção, na ordem.
import { loadEmojiFont } from "@/lib/emojiFont";
import { rasterGlyph } from "./raster";

export interface AtlasRequest {
  id: number;
  groups: string[][];
  /** Lado de cada emoji na folha, em px do dispositivo. */
  cell: number;
  fontPx: number;
  cols: number;
  /** Fonte de emoji escolhida na thread principal (a do usuário ou a embutida). */
  fontUrl: string;
}

export interface AtlasReply {
  id: number;
  group: number;
  bitmap: ImageBitmap | null;
  ms: number;
}

const scope = self as unknown as {
  onmessage: ((ev: MessageEvent<AtlasRequest>) => void) | null;
  postMessage(msg: AtlasReply, transfer?: Transferable[]): void;
};

scope.onmessage = async (ev) => {
  const { id, groups, cell, fontPx, cols, fontUrl } = ev.data;
  // O worker tem o próprio conjunto de fontes: sem carregar aqui, sairiam os emojis do Windows.
  await loadEmojiFont((self as unknown as { fonts: FontFaceSet }).fonts, fontUrl);
  groups.forEach((list, group) => {
    const t0 = performance.now();
    try {
      const rows = Math.max(1, Math.ceil(list.length / cols));
      const canvas = new OffscreenCanvas(cols * cell, rows * cell);
      const ctx = canvas.getContext("2d");
      if (!ctx) throw new Error("sem 2d");
      list.forEach((e, i) => rasterGlyph(ctx, e, (i % cols) * cell, Math.floor(i / cols) * cell, cell, fontPx));
      const bitmap = canvas.transferToImageBitmap();
      scope.postMessage({ id, group, bitmap, ms: performance.now() - t0 }, [bitmap]);
    } catch {
      scope.postMessage({ id, group, bitmap: null, ms: performance.now() - t0 });
    }
  });
};
