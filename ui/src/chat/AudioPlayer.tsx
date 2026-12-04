// Player de áudio e voz embutido na bolha. Quem toca é o backend (um player só para o app);
// cada bolha compara o caminho do que está tocando com o seu para saber se é ela.
import { memo, useCallback, useMemo, useRef, type ReactNode } from "react";
import { IconAudio, IconMic, IconPause, IconPlay } from "@/icons";
import type { Media, Message } from "@/lib/types";
import { backend } from "./backend";
import { duration } from "./labels";
import { runOrToast } from "./Media";
import { download, markHeard, useChatStore } from "./store";
import { Avatar, Spinner } from "@/components";
import { cx } from "./ui";

const SPEEDS = [1, 1.5, 2] as const;
/** Velocidade escolhida por último; vale para o próximo áudio também, como no WhatsApp. */
let preferredSpeed: number = 1;

export const BARS = 64;

/** 64 alturas entre 0 e 1 a partir da forma de onda do backend (qualquer tamanho). */
export function normalizeWaveform(wave: number[]): number[] {
  if (!wave.length) return [];
  const out: number[] = [];
  for (let i = 0; i < BARS; i++) {
    const from = Math.floor((i * wave.length) / BARS);
    const to = Math.max(from + 1, Math.floor(((i + 1) * wave.length) / BARS));
    let peak = 0;
    for (let k = from; k < to && k < wave.length; k++) peak = Math.max(peak, wave[k]!);
    out.push(Math.min(1, Math.max(0, peak / 100)));
  }
  return out;
}

const fmtSpeed = (s: number) => `${String(s).replace(".", ",")}×`;

/**
 * Bolha de voz/áudio no desenho do WhatsApp Desktop atual: play sólido à esquerda, a forma de
 * onda com a bolinha verde, embaixo dela a duração (ou o tempo decorrido tocando) e a hora; à
 * direita a foto de quem mandou com o microfone (verde = não ouvida, azul = ouvida) — que vira a
 * pílula de velocidade enquanto toca. Áudio comum (arquivo) leva o fone laranja no lugar da foto.
 */
export const AudioPlayer = memo(function AudioPlayer({
  message,
  media,
  avatar,
  meta,
}: {
  message: Message;
  media: Media;
  /** Voz: foto de quem mandou (recebida: o contato; própria: a sua). */
  avatar?: { url: string | null; name: string; jid: string } | null;
  /** Hora e tiques, embaixo da onda à direita. */
  meta?: ReactNode;
}) {
  const path = media.localPath;
  const pb = useChatStore((s) => (path && s.playback?.path === path ? s.playback : null));
  const dl = useChatStore((s) => s.downloads[message.key.id]);
  const heardHere = useChatStore((s) => !!s.heard[message.key.id]);
  const track = useRef<HTMLDivElement>(null);

  const totalMs = pb?.durationMs || (media.durationSecs ?? 0) * 1000;
  const finished = pb && !pb.playing && totalMs > 0 && pb.positionMs >= totalMs - 150;
  const posMs = pb && !finished ? pb.positionMs : 0;
  const progress = totalMs > 0 ? Math.min(1, posMs / totalMs) : 0;
  const playing = !!pb?.playing;
  const voice = media.kind === "voice";
  const speed = pb?.speed ?? preferredSpeed;
  const loading = dl?.state === "loading";

  const start = useCallback(
    async (seekMs?: number) => {
      if (!path) return;
      const { api } = backend;
      markHeard(message);
      await api.audioPlay(path);
      if (preferredSpeed !== 1) await api.audioSpeed(preferredSpeed);
      if (seekMs !== undefined) await api.audioSeek(seekMs);
    },
    [path, message],
  );

  const toggle = () => {
    if (!path) {
      if (!loading) void download(message.key, true);
      return;
    }
    if (pb && !finished) runOrToast(backend.api.audioToggle(), "Não deu para pausar o áudio");
    else runOrToast(start(), "Não deu para tocar o áudio");
  };

  const seekTo = (fraction: number) => {
    if (!path || totalMs <= 0) return;
    const ms = Math.round(Math.min(1, Math.max(0, fraction)) * totalMs);
    if (pb && !finished) runOrToast(backend.api.audioSeek(ms), "Não deu para avançar o áudio");
    else runOrToast(start(ms), "Não deu para tocar o áudio");
  };

  const onTrackClick = (e: React.MouseEvent) => {
    const r = track.current?.getBoundingClientRect();
    if (r && r.width > 0) seekTo((e.clientX - r.left) / r.width);
  };

  const onTrackKey = (e: React.KeyboardEvent) => {
    if (!totalMs) return;
    const step = 5000 / totalMs;
    if (e.key === "ArrowRight") seekTo(progress + step);
    else if (e.key === "ArrowLeft") seekTo(progress - step);
    else return;
    e.preventDefault();
  };

  const cycleSpeed = () => {
    const next = SPEEDS[(SPEEDS.indexOf(speed as (typeof SPEEDS)[number]) + 1) % SPEEDS.length]!;
    preferredSpeed = next;
    if (pb) runOrToast(backend.api.audioSpeed(next), "Não deu para mudar a velocidade");
  };

  const wave = media.waveform;
  const bars = useMemo(() => (wave?.length ? normalizeWaveform(wave) : null), [wave]);
  const active = !!pb && !finished && (playing || posMs > 0);
  const shown = active ? posMs / 1000 : (media.durationSecs ?? totalMs / 1000);
  // Ouvida: tocada aqui, ou (própria) o destinatário ouviu — status "played".
  const heard = heardHere || message.status === "played";

  // Arrastar na onda busca (solta = posição final); clique simples também.
  const dragging = useRef(false);
  const fractionAt = (clientX: number) => {
    const r = track.current?.getBoundingClientRect();
    return r && r.width > 0 ? (clientX - r.left) / r.width : null;
  };
  const onPointerDown = (e: React.PointerEvent) => {
    if (!path || e.button !== 0) return;
    dragging.current = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };
  const onPointerUp = (e: React.PointerEvent) => {
    if (!dragging.current) return;
    dragging.current = false;
    const f = fractionAt(e.clientX);
    if (f !== null) seekTo(f);
  };

  return (
    <div className={cx("fz-audio", voice ? "is-voice" : "is-audio", active && "is-active")}>
      <button type="button" className="fz-audio-play" onClick={toggle} aria-label={!path ? "Baixar e tocar" : playing ? "Pausar" : "Tocar"} disabled={loading}>
        {loading ? <Spinner size={24} /> : playing ? <IconPause size={24} fill="currentColor" strokeWidth={0} /> : <IconPlay size={24} fill="currentColor" strokeWidth={0} />}
      </button>
      <div className="fz-audio-main">
        <div
          ref={track}
          className={cx("fz-audio-track", !bars && "is-plain")}
          role="slider"
          tabIndex={path ? 0 : -1}
          aria-label="Posição do áudio"
          aria-valuemin={0}
          aria-valuemax={Math.round(totalMs / 1000)}
          aria-valuenow={Math.round(posMs / 1000)}
          aria-valuetext={duration(posMs / 1000)}
          onClick={path ? undefined : onTrackClick}
          onPointerDown={onPointerDown}
          onPointerUp={onPointerUp}
          onPointerCancel={() => (dragging.current = false)}
          onKeyDown={onTrackKey}
        >
          {bars ? (
            <span className="fz-wave" aria-hidden>
              {bars.map((v, i) => (
                <span key={i} className={cx("fz-wave-bar", (i + 0.5) / BARS <= progress && "is-done")} style={{ height: `${Math.max(14, v * 100)}%` }} />
              ))}
            </span>
          ) : (
            <span className="fz-audio-line" aria-hidden>
              <span className="fz-audio-line-fill" style={{ width: `${progress * 100}%` }} />
            </span>
          )}
          <span className={cx("fz-audio-knob", (heard || active) && "is-heard")} style={{ left: `${progress * 100}%` }} aria-hidden />
        </div>
        <div className="fz-audio-foot">
          <span className="tabular-nums">{duration(shown)}</span>
          {dl?.state === "failed" ? (
            <span className="ml-2 min-w-0 truncate text-danger" role="alert" title={dl.message}>
              Falha no download · toque no play
            </span>
          ) : (
            !voice && media.fileName && <span className="ml-2 min-w-0 truncate">{media.fileName}</span>
          )}
          {meta && <span className="fz-audio-meta">{meta}</span>}
        </div>
      </div>
      <span className="fz-audio-side">
        {active ? (
          <button type="button" className="fz-audio-speed" onClick={cycleSpeed} aria-label={`Velocidade ${fmtSpeed(speed)}`} title="Velocidade de reprodução">
            {fmtSpeed(speed)}
          </button>
        ) : voice ? (
          <span className="fz-audio-avatar">
            <Avatar url={avatar?.url ?? null} name={avatar?.name ?? message.senderName} jid={avatar?.jid ?? message.sender} size={52} />
            <span className={cx("fz-audio-mic", heard && "is-heard")} aria-label={heard ? "Ouvida" : "Não ouvida"} role="img">
              <IconMic size={14} strokeWidth={2.4} />
            </span>
          </span>
        ) : (
          <span className="fz-audio-tile" aria-hidden>
            <IconAudio size={26} />
          </span>
        )}
      </span>
    </div>
  );
});
