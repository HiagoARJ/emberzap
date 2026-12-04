// Toque de ligação próprio, gerado com Web Audio (nenhum arquivo de som): dois tons suaves que se
// alternam duas vezes, depois uma pausa; repete até `stop()`. Volume baixo e envelope curto, sem
// clique no começo/fim de cada nota.

const TONE_A = 659.25; // mi5
const TONE_B = 523.25; // dó5
const NOTE = 0.2; // s
const GAP = 0.06; // s entre notas
const PERIOD = 2.6; // s por ciclo (4 notas + pausa)
// Não há configuração própria de som de ligação (e `messageSound` é de mensagens): toca sempre,
// por isso o volume fica baixo.
const VOLUME = 0.045;

type AudioCtor = typeof AudioContext;

function audioContextCtor(): AudioCtor | null {
  if (typeof window === "undefined") return null;
  const w = window as unknown as { AudioContext?: AudioCtor; webkitAudioContext?: AudioCtor };
  return w.AudioContext ?? w.webkitAudioContext ?? null;
}

function note(ctx: AudioContext, out: AudioNode, freq: number, at: number) {
  const osc = ctx.createOscillator();
  const gain = ctx.createGain();
  osc.type = "sine";
  osc.frequency.value = freq;
  // Um pouco do 2º harmônico deixa o tom menos "bipe de teste".
  const over = ctx.createOscillator();
  const overGain = ctx.createGain();
  over.type = "sine";
  over.frequency.value = freq * 2;
  overGain.gain.value = 0.18;
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(VOLUME, at + 0.02);
  gain.gain.setValueAtTime(VOLUME, at + NOTE - 0.06);
  gain.gain.exponentialRampToValueAtTime(0.0001, at + NOTE);
  osc.connect(gain);
  over.connect(overGain).connect(gain);
  gain.connect(out);
  osc.start(at);
  over.start(at);
  osc.stop(at + NOTE + 0.02);
  over.stop(at + NOTE + 0.02);
}

/** Começa a tocar; devolve a função que para (e libera o AudioContext). Sem Web Audio, não faz nada. */
export function startRingtone(): () => void {
  const Ctor = audioContextCtor();
  if (!Ctor) return () => undefined;
  let ctx: AudioContext;
  try {
    ctx = new Ctor();
  } catch {
    return () => undefined;
  }
  const master = ctx.createGain();
  master.gain.value = 1;
  master.connect(ctx.destination);
  void ctx.resume().catch(() => undefined);

  let next = ctx.currentTime + 0.05;
  const schedule = () => {
    // Agenda com folga de ~1 ciclo à frente; o setInterval só reabastece.
    while (next < ctx.currentTime + PERIOD) {
      [TONE_A, TONE_B, TONE_A, TONE_B].forEach((f, i) => note(ctx, master, f, next + i * (NOTE + GAP)));
      next += PERIOD;
    }
  };
  schedule();
  const timer = setInterval(schedule, 500);

  let stopped = false;
  return () => {
    if (stopped) return;
    stopped = true;
    clearInterval(timer);
    try {
      master.gain.setTargetAtTime(0, ctx.currentTime, 0.03);
    } catch {
      /* contexto já fechado */
    }
    setTimeout(() => void ctx.close().catch(() => undefined), 200);
  };
}
