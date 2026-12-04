/**
 * Simulador dos comandos de Canais (para `lib/mock.ts` e para o laboratório de Status/Canais).
 *
 *   const channels = createMockChannels(emit);
 *   COMMANDS = { ...COMMANDS, ...channels };
 *   // e, para os canais seguidos aparecerem na lista de conversas:
 *   list_chats: async () => channels.__merge_chats({ chats: suaLista() })
 *
 * Comandos: channel_info, search_channels, recommended_channels, follow_channel, unfollow_channel,
 * channel_from_link, create_channel. Auxiliar (não é do contrato): `__merge_chats({ chats })`
 * devolve a lista com os canais seguidos pelo simulador acrescentados e os deixados de seguir
 * removidos. Seguir/deixar/criar emitem `chatsChanged`. Buscar "erro" rejeita (para ver o aviso).
 * Canais, nomes e logotipos são fictícios.
 */
import { normalizeText } from "@/lib/format";
import type { BackendEvent, ChannelInfo, Chat, Jid, LastMessage } from "@/lib/types";
import { channelLogo } from "@/status/art";
import { localUrlOf } from "@/status/files";

type Cmd = (args: any) => Promise<unknown>; // eslint-disable-line @typescript-eslint/no-explicit-any

interface SeedChannel {
  id: string;
  name: string;
  glyph: string;
  description: string;
  subscribers: number;
  verified?: boolean;
  followed?: { ago: number; unread: number; last: Pick<LastMessage, "kind" | "text" | "durationSecs"> };
}

const MIN = 60;
const HOUR = 60 * MIN;

const SEEDS: SeedChannel[] = [
  { id: "198765432100", name: "Rust Brasil", glyph: "RB", description: "Notícias e dicas da linguagem Rust em português.", subscribers: 18_400 },
  {
    id: "100000000001",
    name: "Café com Código", glyph: "CC",
    description: "Uma dica de programação por dia, sem pressa.",
    subscribers: 232_418,
    verified: true,
    followed: { ago: 25 * MIN, unread: 3, last: { kind: "image", text: "Atalhos do terminal que todo mundo deveria saber", durationSecs: null } },
  },
  {
    id: "100000000002",
    name: "Astronomia Hoje", glyph: "AH",
    description: "O céu da semana, eclipses, chuvas de meteoros e fotos do espaço.",
    subscribers: 1_284_000,
    verified: true,
    followed: { ago: 5 * HOUR, unread: 0, last: { kind: "video", text: "Timelapse da Via Láctea no Jalapão", durationSecs: 42 } },
  },
  {
    id: "100000000003",
    name: "Receitas da Vó Nena", glyph: "RV",
    description: "Comida caseira de verdade, passo a passo.",
    subscribers: 87_950,
    followed: { ago: 27 * HOUR, unread: 12, last: { kind: "text", text: "Bolo de fubá cremoso: a receita que vocês pediram!", durationSecs: null } },
  },
  { id: "100000000004", name: "Trilhas do Sul", glyph: "TS", description: "Roteiros de trilhas e acampamentos no Sul do Brasil.", subscribers: 45_210 },
  { id: "100000000005", name: "Jornal do Bairro Jardim", glyph: "JB", description: "O que acontece no bairro, de quem mora aqui.", subscribers: 3_120 },
  { id: "100000000006", name: "Futebol de Várzea SP", glyph: "FV", description: "Resultados, tabelas e lances dos campeonatos amadores.", subscribers: 512_300, verified: true },
  { id: "100000000007", name: "Plantas em Casa", glyph: "PC", description: "Cuidados com plantas para quem mora em apartamento.", subscribers: 164_000 },
  { id: "100000000008", name: "Música Independente BR", glyph: "MI", description: "Lançamentos de artistas independentes toda sexta.", subscribers: 76_480 },
  { id: "100000000009", name: "Cinema de Rua", glyph: "CR", description: "Críticas curtas e a programação dos cinemas de rua.", subscribers: 29_900 },
  { id: "100000000010", name: "Ciência Fácil", glyph: "CF", description: "Ciência explicada sem complicação.", subscribers: 2_480_000, verified: true },
  { id: "100000000011", name: "Ofertas de Viagem", glyph: "OV", description: "Passagens e hospedagens em promoção.", subscribers: 940_120, verified: true },
  { id: "100000000012", name: "Clube do Xadrez", glyph: "CX", description: "Problemas de xadrez diários e torneios online.", subscribers: 11_870 },
  { id: "100000000013", name: "Pets Felizes", glyph: "PF", description: "Adoção responsável, dicas e muitas fotos fofas.", subscribers: 398_000 },
];

const jidOf = (id: string): Jid => `120363${id}@newsletter`;
const codeOf = (id: string) => `0029Va${id.slice(-6)}${id.slice(0, 4)}X`;

export function createMockChannels(emit: (e: BackendEvent) => void): Record<string, Cmd> & { __merge_chats: (a: { chats: Chat[] }) => Promise<Chat[]> } {
  const now = () => Math.floor(Date.now() / 1000);
  const t0 = now();
  const dir = new Map<Jid, ChannelInfo>();
  const chats = new Map<Jid, Chat>();
  const unfollowed = new Set<Jid>();
  let created = 0;

  const chatFor = (info: ChannelInfo, ts: number, unread: number, last: LastMessage | null, preview: string | null): Chat => ({
    jid: info.jid,
    kind: "newsletter",
    displayName: info.name,
    lastTs: ts,
    lastPreview: preview,
    unread,
    archived: false,
    pinned: false,
    mutedUntil: null,
    avatarUrl: info.avatarUrl,
    lastMessage: last,
    disappearingSecs: null,
    lists: [],
  });

  for (const s of SEEDS) {
    const info: ChannelInfo = {
      jid: jidOf(s.id),
      name: s.name,
      description: s.description,
      avatarUrl: channelLogo(s.name, s.glyph),
      subscribers: s.subscribers,
      verified: Boolean(s.verified),
      role: s.followed ? "subscriber" : "guest",
      inviteCode: codeOf(s.id),
    };
    dir.set(info.jid, info);
    if (s.followed) {
      const last: LastMessage = { fromMe: false, senderName: s.name, senderSaved: true, status: "read", ...s.followed.last };
      chats.set(info.jid, chatFor(info, t0 - s.followed.ago, s.followed.unread, last, s.followed.last.text));
    }
  }
  // "Rust Brasil" já vem seguido pela lista da casca (`mock.ts`).
  dir.get(jidOf("198765432100"))!.role = "subscriber";

  const changed = () => emit({ type: "chatsChanged" });
  const need = (jid: unknown): ChannelInfo => {
    const info = typeof jid === "string" ? dir.get(jid) : undefined;
    if (!info) throw new Error("Canal não encontrado.");
    return info;
  };
  const isFollowed = (info: ChannelInfo) => info.role !== "guest";
  const copy = (i: ChannelInfo): ChannelInfo => ({ ...i });

  return {
    channel_info: async (a: { jid?: Jid }) => copy(need(a?.jid)),

    search_channels: async (a: { query?: string }) => {
      const q = normalizeText(String(a?.query ?? ""));
      await new Promise((r) => setTimeout(r, 250));
      if (q.includes("erro")) throw new Error("O servidor não permitiu a busca agora.");
      if (q.length < 2) return [];
      return [...dir.values()]
        .filter((i) => normalizeText(i.name).includes(q) || normalizeText(i.description ?? "").includes(q))
        .sort((x, y) => (y.subscribers ?? 0) - (x.subscribers ?? 0))
        .map(copy);
    },

    recommended_channels: async () =>
      [...dir.values()]
        .filter((i) => !isFollowed(i))
        .sort((x, y) => Number(y.verified) - Number(x.verified) || (y.subscribers ?? 0) - (x.subscribers ?? 0))
        .slice(0, 8)
        .map(copy),

    follow_channel: async (a: { jid?: Jid }) => {
      const info = need(a?.jid);
      await new Promise((r) => setTimeout(r, 300));
      if (isFollowed(info)) return;
      info.role = "subscriber";
      info.subscribers = (info.subscribers ?? 0) + 1;
      unfollowed.delete(info.jid);
      if (!chats.has(info.jid)) chats.set(info.jid, chatFor(info, now(), 0, null, null));
      changed();
    },

    unfollow_channel: async (a: { jid?: Jid }) => {
      const info = need(a?.jid);
      if (info.role === "owner") throw new Error("Você é o dono deste canal: para sair, exclua o canal no celular.");
      info.role = "guest";
      info.subscribers = Math.max(0, (info.subscribers ?? 1) - 1);
      chats.delete(info.jid);
      unfollowed.add(info.jid);
      changed();
    },

    channel_from_link: async (a: { link?: string }) => {
      const raw = String(a?.link ?? "").trim();
      const code = raw.match(/channel\/([A-Za-z0-9]+)/)?.[1] ?? (/^[A-Za-z0-9]{10,}$/.test(raw) ? raw : null);
      if (!code) throw new Error("Esse link não é de um canal do WhatsApp.");
      const info = [...dir.values()].find((i) => i.inviteCode === code);
      if (!info) throw new Error("Canal não encontrado. O link pode ter expirado.");
      return copy(info);
    },

    create_channel: async (a: { name?: string; description?: string | null; picturePath?: string | null }) => {
      const name = String(a?.name ?? "").trim();
      if (!name) throw new Error("Dê um nome ao canal.");
      if ([...name].length > 100) throw new Error("O nome do canal aceita até 100 caracteres.");
      await new Promise((r) => setTimeout(r, 500));
      const id = `2000${String(++created).padStart(8, "0")}`;
      const info: ChannelInfo = {
        jid: jidOf(id),
        name,
        description: a.description?.trim() || null,
        avatarUrl: (a.picturePath && localUrlOf(a.picturePath)) || channelLogo(name, [...name][0]!.toUpperCase()),
        subscribers: 1,
        verified: false,
        role: "owner",
        inviteCode: codeOf(id),
      };
      dir.set(info.jid, info);
      chats.set(info.jid, chatFor(info, now(), 0, null, null));
      changed();
      return copy(info);
    },

    __merge_chats: async (a: { chats: Chat[] }) => {
      const base = (a?.chats ?? []).filter((c) => !unfollowed.has(c.jid));
      const have = new Set(base.map((c) => c.jid));
      return [...base, ...[...chats.values()].filter((c) => !have.has(c.jid))];
    },
  };
}
