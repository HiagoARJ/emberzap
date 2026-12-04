// Painel de expressões (Emoji | GIF | Figurinhas), no modelo do WhatsApp Desktop.
//
// Uso no compositor (recomendado — abre em 1 quadro a partir da 2ª vez):
//   const [everOpened, setEverOpened] = useState(false);   // vira true no 1º clique
//   {everOpened && (
//     <ExpressionPicker open={pickerOpen} anchorEl={emojiBtn.current} chat={jid} anchor="composer"
//                       quoted={replyKey} onEmoji={insertAtCaret} onClose={() => setPickerOpen(false)} />
//   )}
// - Montar só na 1ª abertura e depois alternar `open` (não desmontar): fechado, fica oculto.
// - `anchorEl`: cartão `position: fixed` acima dele, alinhado à esquerda. Sem `anchorEl`, o cartão
//   fica no fluxo (para pôr dentro de um popover próprio). Cliques no `anchorEl` ou em qualquer
//   elemento com `data-xp-keep` não fecham o painel.
// - `anchor="reaction" | "status"`: só a aba Emoji.
// - Emoji não fecha o painel (`onEmoji`); figurinha/GIF enviam (`api.sendPickerMedia`) e chamam `onClose`.
// - Os dados de emoji são um chunk à parte, pré-carregado no ócio depois que o app carrega; as
//   folhas de sprites dos emojis são desenhadas num worker logo em seguida (ver glyphs.ts).
import "./picker.css";
import { loadEmojiFont } from "@/lib/emojiFont";
import { loadEmojiData } from "./emoji";
import { startEmojiAtlas } from "./EmojiPane";

export { ExpressionPicker, type ExpressionPickerProps, type ExpressionTab } from "./ExpressionPicker";
export { installPickerBackend, type PickerBackend } from "./backend";

/**
 * Carrega e indexa os dados de emoji e começa a desenhar as folhas de sprites num worker (uma
 * vez). Seguro chamar várias vezes.
 */
export function prewarmExpressionPicker(): void {
  void loadEmojiFont(document.fonts);
  void loadEmojiData().then(startEmojiAtlas);
}

declare global {
  interface Window {
    /** O laboratório mede a 1ª abertura "a frio" com isto. */
    __fzPickerNoPrewarm?: boolean;
  }
}

if (typeof window !== "undefined" && typeof document !== "undefined") {
  const idle = (cb: () => void) =>
    "requestIdleCallback" in window ? window.requestIdleCallback(cb, { timeout: 4000 }) : setTimeout(cb, 600);
  const go = () => idle(() => !window.__fzPickerNoPrewarm && prewarmExpressionPicker());
  if (document.readyState === "complete") go();
  else window.addEventListener("load", go, { once: true });
}
