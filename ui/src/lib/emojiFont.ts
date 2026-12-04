// Emojis no estilo redondo (Noto Color Emoji, licença OFL) em vez dos 3D do Windows, iguais em
// mensagens, lista, reações e no seletor. A fonte vem embutida no app (sem internet) e vale só
// para os caracteres de emoji: letras, números, ©, ™ e setas continuam na fonte do texto.
// Em Configurações › Conversas o usuário pode trocar por uma fonte própria (`customEmojiFontUrl`).
import embeddedFontUrl from "@fontsource/noto-color-emoji/files/noto-color-emoji-emoji-400-normal.woff2?url";

/** Nome próprio, para não depender de uma "Noto Color Emoji" instalada (ou não) no Windows. */
export const EMOJI_FAMILY = "FzEmoji";

export const EMBEDDED_EMOJI_FONT_URL = embeddedFontUrl;

// Faixas de emoji. Ficam de fora 0–9, #, * (bases de teclas), ©, ®, ™ e as setas, que no
// WhatsApp aparecem como texto.
const EMOJI_UNICODE_RANGE = [
  "U+203C",
  "U+2049",
  "U+2139",
  "U+231A-231B",
  "U+2328",
  "U+23CF",
  "U+23E9-23F3",
  "U+23F8-23FA",
  "U+24C2",
  "U+25AA-25AB",
  "U+25B6",
  "U+25C0",
  "U+25FB-25FE",
  "U+2600-27BF",
  "U+2934-2935",
  "U+2B05-2B07",
  "U+2B1B-2B1C",
  "U+2B50",
  "U+2B55",
  "U+3030",
  "U+303D",
  "U+3297",
  "U+3299",
  "U+FE0F",
  "U+200D",
  "U+20E3",
  "U+1F000-1FAFF",
  "U+E0020-E007F",
].join(", ");

// Qual fonte usar só se sabe depois de ler as configurações; quem carrega espera essa escolha
// (com limite, para nunca ficar sem emoji se as configurações demorarem).
let choose: (url: string) => void = () => undefined;
const chosen = new Promise<string>((resolve) => {
  choose = resolve;
  setTimeout(() => resolve(EMBEDDED_EMOJI_FONT_URL), 4000);
});

/** Define a fonte da sessão: a do usuário ou, com `null`, a embutida. Vale só na primeira vez. */
export function chooseEmojiFont(customUrl: string | null): void {
  choose(customUrl || EMBEDDED_EMOJI_FONT_URL);
}

/** URL da fonte escolhida para esta sessão (o worker do seletor recebe esta). */
export function chosenEmojiFontUrl(): Promise<string> {
  return chosen;
}

const loaded = new WeakMap<FontFaceSet, Promise<void>>();

/**
 * Registra a fonte no conjunto de fontes do documento ou do worker (cada um tem o seu) e espera
 * carregar. Seguro chamar várias vezes; se a do usuário falhar, cai na embutida e, se esta
 * também falhar, ficam os emojis do sistema, sem erro.
 */
export function loadEmojiFont(set: FontFaceSet, url?: string): Promise<void> {
  let p = loaded.get(set);
  if (!p) {
    const add = async (src: string) => {
      const face = new FontFace(EMOJI_FAMILY, `url("${src}")`, { unicodeRange: EMOJI_UNICODE_RANGE, display: "swap" });
      set.add(face);
      try {
        await face.load();
        return true;
      } catch (e) {
        set.delete(face);
        console.warn("fonte de emoji não carregou", src, e);
        return false;
      }
    };
    p = (async () => {
      const src = url ?? (await chosen);
      if (!(await add(src)) && src !== EMBEDDED_EMOJI_FONT_URL) await add(EMBEDDED_EMOJI_FONT_URL);
    })();
    loaded.set(set, p);
  }
  return p;
}
