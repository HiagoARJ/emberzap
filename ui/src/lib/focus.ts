/** A janela está à frente e em foco: a conversa aberta está sendo lida agora. Minimizada (o
 *  WebView2 fica oculto) ou atrás de outra janela, não está. */
export function windowIsActive(): boolean {
  return document.visibilityState === "visible" && document.hasFocus();
}
