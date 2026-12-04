/**
 * Simulador das ligações para o navegador (`pnpm dev` e o laboratório). Nada de dados reais: nomes,
 * números (faixa fictícia 55 11 95550-xxxx) e avatares (SVG gerado) são inventados aqui.
 *
 *   const commands = createMockCalls(emit);   // emit = envia um `BackendEvent` em `wa://event`
 *   commands.list_calls({}) …                  // comandos em snake_case, como o `invoke` do Tauri
 *
 * Comandos: list_calls, active_call, start_call, accept_call, reject_call, end_call, set_call_muted,
 * clear_call_log. Extras só do simulador: mock_ring_call ({ jid? }), mock_call_contacts e
 * mock_audio_devices (o `list_audio_devices` de verdade é do `lib/mock.ts`; não é sobrescrito aqui).
 *
 * Ciclo de saída: calling (~2,4 s) → connecting (~1 s) → active … end_call → ended.
 * URL: ?ring=1 (ligação recebida ~0,8 s depois de criar), ?active=1 (já começa numa ligação ativa),
 *      ?callfail=1 (start_call rejeita, para ver o toast), ?noanswer=1 (ninguém atende).
 */
import { phoneFromJid } from "@/lib/format";
import type { ActiveCall, AudioDevices, BackendEvent, CallLogEntry, Contact, Jid } from "@/lib/types";

type Emit = (ev: BackendEvent) => void;
type Command = (args: any) => Promise<unknown>; // eslint-disable-line @typescript-eslint/no-explicit-any

const MIN = 60;
const HOUR = 3600;
const DAY = 86400;

/** Avatar fictício: degradê + figura simples, determinístico por semente. */
export function mockAvatar(seed: number): string {
  const hues = [12, 38, 152, 196, 222, 262, 300, 336];
  const h = hues[seed % hues.length]!;
  const h2 = (h + 40) % 360;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="hsl(${h} 62% 62%)"/><stop offset="1" stop-color="hsl(${h2} 58% 40%)"/></linearGradient></defs>` +
    `<rect width="96" height="96" fill="url(#g)"/>` +
    (seed % 3 === 0
      ? `<circle cx="72" cy="24" r="10" fill="hsl(48 95% 75%)" opacity=".9"/><path d="M0 74 30 46l18 16 14-12 34 30v18H0Z" fill="hsl(${h2} 40% 26%)" opacity=".85"/>`
      : `<circle cx="48" cy="38" r="17" fill="hsl(${h} 40% 92%)" opacity=".95"/><path d="M14 96c2-20 16-32 34-32s32 12 34 32Z" fill="hsl(${h} 40% 92%)" opacity=".95"/>`) +
    `</svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const jidOf = (n: number): Jid => `55119555${String(n).padStart(5, "0")}@s.whatsapp.net`;

interface Person {
  jid: Jid;
  name: string;
  avatarUrl: string | null;
}

const PEOPLE: Person[] = [
  { jid: jidOf(1001), name: "Marina Teixeira", avatarUrl: mockAvatar(1) },
  { jid: jidOf(1002), name: "Rafael Quintana", avatarUrl: null },
  { jid: jidOf(1003), name: "Beatriz Lobo", avatarUrl: mockAvatar(3) },
  { jid: jidOf(1004), name: "Caio Andrade", avatarUrl: mockAvatar(4) },
  { jid: jidOf(1005), name: "Lívia Prado", avatarUrl: null },
  { jid: jidOf(1006), name: "Otávio Ramos", avatarUrl: mockAvatar(6) },
  { jid: jidOf(1007), name: "Helena Duarte", avatarUrl: mockAvatar(7) },
  { jid: jidOf(1008), name: "Tio Jorge", avatarUrl: null },
  { jid: jidOf(1009), name: "Ju Martins", avatarUrl: mockAvatar(9) },
  { jid: jidOf(1010), name: "Pedro Saraiva", avatarUrl: mockAvatar(10) },
  { jid: jidOf(1011), name: "Ana Clara Vilela", avatarUrl: mockAvatar(11) },
  { jid: jidOf(1012), name: "Studio Pilates Aurora", avatarUrl: mockAvatar(12) },
];

/** Contatos fictícios do simulador (o laboratório usa como `list_contacts`). */
export const MOCK_CALL_CONTACTS: Contact[] = PEOPLE.map((p) => ({ jid: p.jid, name: p.name, pushName: p.name.split(" ")[0]!, displayName: p.name, avatarUrl: p.avatarUrl }));

/** Dispositivos fictícios para os menus de microfone/alto-falante da janela da ligação. */
export const MOCK_AUDIO_DEVICES: AudioDevices = {
  inputs: [
    { id: "in-array", name: "Microfone (Matriz de microfones)", isDefault: true },
    { id: "in-headset", name: "Microfone do headset (Bluetooth)", isDefault: false },
    { id: "in-usb", name: "Microfone USB de mesa", isDefault: false },
  ],
  outputs: [
    { id: "out-speakers", name: "Alto-falantes (Realtek Audio)", isDefault: true },
    { id: "out-headset", name: "Fones do headset (Bluetooth)", isDefault: false },
    { id: "out-hdmi", name: "Monitor (Áudio HDMI)", isDefault: false },
  ],
};

/** Dois favoritos para o laboratório já abrir com a seção preenchida. */
export const MOCK_FAVORITES: Jid[] = [PEOPLE[0]!.jid, PEOPLE[6]!.jid];

function person(jid: Jid): Person {
  return PEOPLE.find((p) => p.jid === jid) ?? { jid, name: phoneFromJid(jid) ?? jid.split("@")[0]!, avatarUrl: null };
}

function seedHistory(now: number): CallLogEntry[] {
  let seq = 0;
  const e = (p: Person | Jid, ago: number, o: Partial<CallLogEntry>): CallLogEntry => {
    const who = typeof p === "string" ? person(p) : p;
    return {
      id: `mockcall-${++seq}`,
      peer: who.jid,
      peerName: who.name,
      avatarUrl: who.avatarUrl,
      video: false,
      direction: "outgoing",
      outcome: "answered",
      timestamp: now - ago,
      durationSecs: null,
      count: 1,
      ...o,
    };
  };
  const [marina, rafael, beatriz, caio, livia, otavio, helena, jorge, ju] = PEOPLE as [Person, Person, Person, Person, Person, Person, Person, Person, Person];
  const today = new Date(now * 1000);
  const minutesToday = today.getHours() * 60 + today.getMinutes();
  // "Hoje" de verdade mesmo de madrugada: no máximo até a meia-noite.
  const t = (mins: number) => Math.min(mins, Math.max(1, minutesToday - 1)) * MIN;
  return [
    e(marina, t(24), { direction: "outgoing", outcome: "answered", durationSecs: 312 }),
    e(rafael, t(95), { direction: "incoming", outcome: "missed" }),
    e(rafael, t(98), { direction: "incoming", outcome: "missed" }),
    e(rafael, t(103), { direction: "incoming", outcome: "declined" }),
    e(beatriz, DAY + 2 * HOUR, { direction: "incoming", outcome: "answered", video: true, durationSecs: 1520 }),
    e(caio, DAY + 5 * HOUR, { direction: "outgoing", outcome: "unanswered" }),
    e(jidOf(4321), 2 * DAY + 3 * HOUR, { direction: "incoming", outcome: "missed" }),
    e(livia, 3 * DAY, { direction: "incoming", outcome: "elsewhere" }),
    e(otavio, 4 * DAY + HOUR, { direction: "outgoing", outcome: "declined", video: true }),
    e(helena, 9 * DAY, { direction: "incoming", outcome: "answered", durationSecs: 64 }),
    // Já agrupada "pelo backend": 2 ligações numa linha.
    e(jorge, 12 * DAY, { direction: "outgoing", outcome: "answered", durationSecs: 845, count: 2 }),
    e(ju, 20 * DAY, { direction: "incoming", outcome: "declined" }),
  ];
}

export function createMockCalls(emit: Emit): Record<string, Command> {
  const params = typeof window !== "undefined" ? new URLSearchParams(window.location.search) : new URLSearchParams();
  const nowSecs = () => Math.floor(Date.now() / 1000);
  let log = seedHistory(nowSecs());
  let active: ActiveCall | null = null;
  let seq = 0;
  const timers = new Set<ReturnType<typeof setTimeout>>();
  const later = (ms: number, fn: () => void) => {
    const id = setTimeout(() => {
      timers.delete(id);
      fn();
    }, ms);
    timers.add(id);
  };
  const clearTimers = () => {
    timers.forEach(clearTimeout);
    timers.clear();
  };

  const publish = () => active && emit({ type: "call", call: { ...active } });
  const setState = (patch: Partial<ActiveCall>) => {
    if (!active) return;
    active = { ...active, ...patch };
    publish();
  };

  const record = (c: ActiveCall, outcome: CallLogEntry["outcome"]) => {
    log = [
      {
        id: `mockcall-new-${++seq}`,
        peer: c.peer,
        peerName: c.peerName,
        avatarUrl: c.avatarUrl,
        video: c.video,
        direction: c.direction,
        outcome,
        timestamp: nowSecs(),
        durationSecs: c.startedAt ? nowSecs() - c.startedAt : null,
        count: 1,
      },
      ...log,
    ];
    emit({ type: "callsChanged" });
  };

  const finish = (reason: string, outcome: CallLogEntry["outcome"]) => {
    if (!active) return;
    clearTimers();
    const c = { ...active, state: "ended" as const, endReason: reason };
    active = null;
    emit({ type: "call", call: c });
    record(c, outcome);
  };

  const find = (id: unknown) => {
    if (!active || active.id !== id) throw new Error("Essa ligação já terminou.");
    return active;
  };

  const ring = (jid?: Jid) => {
    if (active) return;
    const p = person(jid ?? PEOPLE[2]!.jid);
    active = { id: `mockring-${++seq}`, peer: p.jid, peerName: p.name, avatarUrl: p.avatarUrl, direction: "incoming", video: false, state: "ringing", startedAt: null, muted: false, endReason: null };
    publish();
    later(30_000, () => active?.state === "ringing" && finish("Não atendida", "missed"));
  };

  const commands: Record<string, Command> = {
    list_calls: async () => structuredClone(log),
    active_call: async () => (active ? { ...active } : null),
    start_call: async (a: { jid: Jid }) => {
      if (params.get("callfail")) throw new Error("Ligações de voz ainda não estão disponíveis nesta conta (recurso experimental).");
      if (active) throw new Error("Já existe uma ligação em andamento.");
      const p = person(a.jid);
      active = { id: `mockout-${++seq}`, peer: p.jid, peerName: p.name, avatarUrl: p.avatarUrl, direction: "outgoing", video: false, state: "calling", startedAt: null, muted: false, endReason: null };
      publish();
      if (params.get("noanswer")) {
        later(5000, () => finish("Sem resposta", "unanswered"));
        return;
      }
      later(2400, () => setState({ state: "connecting" }));
      later(3400, () => setState({ state: "active", startedAt: nowSecs() }));
    },
    accept_call: async (a: { id: string }) => {
      const c = find(a.id);
      if (c.state !== "ringing") throw new Error("A ligação não está mais tocando.");
      clearTimers();
      setState({ state: "connecting" });
      later(900, () => setState({ state: "active", startedAt: nowSecs() }));
    },
    reject_call: async (a: { id: string }) => {
      find(a.id);
      finish("Recusada", "declined");
    },
    end_call: async (a: { id: string }) => {
      const c = find(a.id);
      if (c.state === "ringing" && c.direction === "incoming") finish("Recusada", "declined");
      else if (c.state === "active") finish("Ligação encerrada", "answered");
      else finish("Ligação cancelada", "unanswered");
    },
    set_call_muted: async (a: { id: string; muted: boolean }) => {
      find(a.id);
      setState({ muted: !!a.muted });
    },
    clear_call_log: async () => {
      log = [];
      emit({ type: "callsChanged" });
    },
    mock_ring_call: async (a: { jid?: Jid } | undefined) => ring(a?.jid),
    mock_call_contacts: async () => structuredClone(MOCK_CALL_CONTACTS),
    mock_audio_devices: async () => structuredClone(MOCK_AUDIO_DEVICES),
  };

  if (params.get("ring")) setTimeout(() => ring(), 800);
  if (params.get("active")) {
    const p = PEOPLE[0]!;
    active = { id: `mockout-${++seq}`, peer: p.jid, peerName: p.name, avatarUrl: p.avatarUrl, direction: "outgoing", video: false, state: "active", startedAt: nowSecs() - 83, muted: false, endReason: null };
    setTimeout(publish, 300);
  }
  if (typeof window !== "undefined") {
    (window as unknown as Record<string, unknown>).__fzCalls = { ring, end: () => active && void commands.end_call!({ id: active.id }), state: () => active };
  }
  return commands;
}
