// Áudios de voz em sequência tocam em fila, como no WhatsApp: quando um termina, começa o
// seguinte (se a mensagem logo depois também for de voz). Funções puras; quem toca é a loja.
import type { Message, PlaybackState } from "@/lib/types";

/** Terminou de tocar: parou sozinho no fim (não foi pausa nem troca de áudio). O player avisa
 *  com `ended` e volta a posição a zero; sem `ended` (simulação), vale a posição no fim. */
export function playbackEnded(prev: PlaybackState | null, next: PlaybackState): boolean {
  if (!prev?.playing || !next.path || prev.path !== next.path || next.playing) return false;
  return next.ended === true || (next.durationMs > 0 && next.positionMs >= next.durationMs - 300);
}

/** Mensagem de voz logo depois da que tem o arquivo `path`, se for de voz também. */
export function nextVoiceAfter(messages: readonly Message[], path: string): Message | null {
  const i = messages.findIndex((m) => m.content.type === "media" && m.content.media.localPath === path);
  const current = messages[i];
  if (current?.content.type !== "media" || current.content.media.kind !== "voice") return null;
  const next = messages[i + 1];
  return next?.content.type === "media" && next.content.media.kind === "voice" ? next : null;
}
