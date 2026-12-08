// Estado da conversa aberta (só uma por vez). As ações ficam fora do `create` para poderem ser
// chamadas de qualquer lugar sem assinar a loja; quem desenha assina fatias pequenas.
import { create } from "zustand";
import { toast } from "sonner";
import type { AudioEvent, BackendEvent, Chat, ChatActivity, Jid, MediaKind, Message, MessageKey, PinnedMessage, PlaybackState } from "@/lib/types";
import { errorMessage } from "@/lib/ipc";
import { windowIsActive } from "@/lib/focus";
import { useUi } from "@/stores/ui";
import { backend } from "./backend";
import { DownloadQueue } from "./autoDownload";
import { nextVoiceAfter, playbackEnded } from "./autoplay";
import { mergeLatest, mergeOlder } from "./merge";
import type { Summary } from "./messages";

/** Mensagens por página, na abertura e ao rolar para cima. */
export const PAGE = 60;
/** Páginas antigas, ao rolar para cima: maiores, para chegar ao começo com menos idas ao backend
 *  (a lista é virtualizada, então o tamanho da página não pesa no desenho). */
export const OLDER_PAGE = 120;
/** Sem novidade nesse tempo, "digitando…" some do cabeçalho. */
const ACTIVITY_TTL_MS = 10_000;
/** Sem `mediaDownloaded` nesse tempo, o download é dado como perdido. */
const DOWNLOAD_TIMEOUT_MS = 180_000;
const HIGHLIGHT_MS = 1_800;

export interface ReplyTarget {
  key: MessageKey;
  sender: Jid;
  name: string;
  own: boolean;
  /** O que aparece na barra "Respondendo a…": tipo (ícone) e texto. */
  summary: Summary;
  /** "Responder em particular": a mensagem é deste grupo (a barra mostra "Nome · Grupo"). */
  fromChat?: { jid: Jid; name: string };
}

export interface Attachment {
  id: string;
  path: string;
  name: string;
  size: number | null;
  kind: MediaKind;
  /** URL para pré-visualizar (objeto do navegador ou `convertFileSrc`), quando dá. */
  previewUrl: string | null;
  caption: string;
}

export type DownloadState = { state: "loading" } | { state: "failed"; message: string };

export interface RecordingState {
  starting: boolean;
  level: number;
  elapsedMs: number;
  /** Últimos níveis, para o medidor que corre. */
  levels: number[];
}

interface ChatState {
  jid: Jid | null;
  chat: Chat | null;
  ownJid: Jid | null;
  /** Nome de exibição dos contatos conhecidos, para quem ainda não mandou mensagem aqui. */
  contacts: Map<Jid, string>;
  /** Foto dos contatos (`avatarUrl`), para o avatar ao lado das bolhas em grupos. */
  avatars: Map<Jid, string>;
  messages: Message[];
  hasMore: boolean;
  loading: boolean;
  loadingOlder: boolean;
  loadError: string | null;
  activity: Record<Jid, { activity: ChatActivity; at: number }>;
  presence: { online: boolean; lastSeen: number | null } | null;
  downloads: Record<string, DownloadState>;
  heard: Record<string, true>;
  playback: PlaybackState | null;
  /** Mensagens fixadas no topo da conversa aberta (mais recente primeiro). */
  pinned: PinnedMessage[];
  /** Figurinha com som tocando agora (o botão dela mostra o alto-falante ligado). */
  stickerSound: { id: string; path: string } | null;
  recording: RecordingState | null;
  highlightId: string | null;
  /** Pedido de rolar até uma mensagem (o número muda a cada pedido). */
  jump: { id: string; n: number } | null;
  /** Pedido de ir para o fim (depois de enviar). */
  toEnd: number;
  unseen: number;
  atEnd: boolean;
  reply: ReplyTarget | null;
  editing: { key: MessageKey; original: string } | null;
  attachments: Attachment[];
  panel: "none" | "info";
  searchOpen: boolean;
  /** Modo "Selecionar mensagens" (menu ⋮): caixas nas bolhas e a barra no lugar do compositor. */
  selecting: boolean;
  selected: Record<string, true>;
  /** Pede foco no compositor (o número muda a cada pedido). */
  focusComposer: number;
}

const initial = (): Omit<ChatState, "ownJid" | "playback" | "stickerSound" | "contacts" | "avatars"> => ({
  jid: null,
  chat: null,
  messages: [],
  hasMore: true,
  loading: false,
  loadingOlder: false,
  loadError: null,
  activity: {},
  presence: null,
  downloads: {},
  heard: {},
  pinned: [],
  recording: null,
  highlightId: null,
  jump: null,
  toEnd: 0,
  unseen: 0,
  atEnd: true,
  reply: null,
  editing: null,
  attachments: [],
  panel: "none",
  searchOpen: false,
  selecting: false,
  selected: {},
  focusComposer: 0,
});

export const useChatStore = create<ChatState>(() => ({
  ...initial(),
  ownJid: null,
  playback: null,
  stickerSound: null,
  contacts: new Map(),
  avatars: new Map(),
}));

const get = useChatStore.getState;
const set = useChatStore.setState;

/** Rascunhos por conversa: o texto o compositor lê ao montar; a resposta, `openChat`. */
export const drafts = new Map<Jid, { text: string; reply: ReplyTarget | null }>();

/** Sobe a cada troca de conversa; respostas atrasadas da conversa anterior são descartadas. */
let generation = 0;
let reloading = false;
let reloadAgain = false;
const playAfterDownload = new Set<string>();
const downloadTimers = new Map<string, ReturnType<typeof setTimeout>>();
let activityTimer: ReturnType<typeof setTimeout> | null = null;
let highlightTimer: ReturnType<typeof setTimeout> | null = null;

/** "5511…:12@s.whatsapp.net" → "5511…@s.whatsapp.net": o sufixo de aparelho não identifica a pessoa. */
export function bareJid(jid: Jid): Jid {
  return jid.replace(/:\d+@/, "@");
}

/** Remetentes das nossas próprias mensagens; cobre conta e mensagens com JIDs diferentes
 *  (ex.: LID e número), que o backend pode misturar. */
const selfSenders = new Set<Jid>();

export function isOwn(jid: Jid, own: Jid | null): boolean {
  const bare = bareJid(jid);
  return (own !== null && bare === own) || selfSenders.has(bare);
}

export async function openChat(jid: Jid | null): Promise<void> {
  const gen = ++generation;
  for (const t of downloadTimers.values()) clearTimeout(t);
  downloadTimers.clear();
  playAfterDownload.clear();
  queue.reset();
  set({ ...initial(), jid, loading: jid !== null, reply: jid ? (drafts.get(jid)?.reply ?? null) : null });
  if (!jid) return;
  const { api } = backend;

  void ensureOwnJid();
  if (!get().contacts.size) void loadContacts();
  void api
    .getChat(jid)
    .then((chat) => gen === generation && set({ chat }))
    .catch(() => undefined);

  try {
    const page = await api.listMessages(jid, null, PAGE);
    if (gen !== generation) return;
    const { messages } = mergeLatest([], page);
    // Marcar como lida na abertura é da casca (`useUi.openChat`); aqui só o que chega depois.
    set({ messages, hasMore: page.length >= PAGE, loading: false });
    learnOwnJid(messages);
    void loadPinned(jid);
    // Aberta por uma citação de outra conversa: vai direto para a mensagem citada.
    if (pendingJump?.jid === jid) {
      const id = pendingJump.id;
      pendingJump = null;
      void jumpTo(id);
    }
  } catch (e) {
    if (gen === generation) set({ loading: false, loadError: errorMessage(e) });
  }
  const chat = get().chat ?? (await api.getChat(jid).catch(() => null));
  if (gen === generation && (chat?.kind ?? (jid.endsWith("@s.whatsapp.net") ? "direct" : null)) === "direct") {
    void api.subscribePresence(jid).catch(() => undefined);
  }
}

/** Relê as fixadas da conversa (na abertura e a cada mudança de mensagens dela). */
async function loadPinned(jid: Jid) {
  try {
    const pinned = await backend.api.listPinned(jid);
    if (get().jid === jid) set({ pinned: Array.isArray(pinned) ? pinned : [] });
  } catch {
    // Sem a lista, a faixa de fixadas só não aparece.
  }
}

/** Conversa a abrir já indo para uma mensagem (citação de outra conversa). */
let pendingJump: { jid: Jid; id: string } | null = null;

/** Abre outra conversa e rola até a mensagem `id` dela assim que carregar. */
export function openChatAt(jid: Jid, id: string) {
  pendingJump = { jid, id };
  useUi.getState().openChat(jid);
}

/** Abre a conversa particular com quem enviou (nome no grupo, "Conversar com…"). */
export function openDirect(sender: Jid) {
  useUi.getState().openChat(bareJid(sender));
}

/** "Responder em particular": abre a conversa com quem escreveu no grupo com a resposta já
 *  pronta, citando a mensagem do grupo (quem recebe vê "Nome · Grupo" na citação). */
export function startPrivateReply(target: ReplyTarget, groupName: string) {
  const dm = bareJid(target.sender);
  const group = target.key.chat;
  drafts.set(dm, { text: drafts.get(dm)?.text ?? "", reply: { ...target, fromChat: { jid: group, name: groupName } } });
  useUi.getState().openChat(dm);
}

async function loadContacts() {
  try {
    const list = await backend.api.listContacts();
    const avatars = new Map<Jid, string>();
    for (const c of list) if (c.avatarUrl) avatars.set(bareJid(c.jid), c.avatarUrl);
    set({ contacts: new Map(list.map((c) => [bareJid(c.jid), c.displayName])), avatars });
  } catch {
    // Sem lista de contatos os nomes caem para o que as mensagens trazem ou para o número.
  }
}

const avatarAsked = new Set<Jid>();

/**
 * Pede ao backend a foto de um participante uma vez por sessão; ela chega por `contactsChanged`.
 * `group` (o grupo onde a pessoa apareceu) deixa o WhatsApp mostrar a foto de quem não está na agenda.
 */
export function requestAvatar(jid: Jid, group: Jid | null = null) {
  if (avatarAsked.has(jid) || get().avatars.has(jid)) return;
  avatarAsked.add(jid);
  void backend.api.fetchAvatar(jid, group).catch(() => undefined);
}

let ownJidAsked = false;
async function ensureOwnJid() {
  if (get().ownJid || ownJidAsked) return;
  ownJidAsked = true;
  try {
    const account = await backend.api.account();
    if (account) set({ ownJid: bareJid(account.jid) });
  } catch {
    ownJidAsked = false;
  }
}

function learnOwnJid(messages: Message[]) {
  for (const m of messages) if (m.key.fromMe && m.sender) selfSenders.add(bareJid(m.sender));
  if (get().ownJid) return;
  const mine = messages.find((m) => m.key.fromMe && m.sender);
  if (mine) set({ ownJid: bareJid(mine.sender) });
}

/** Relê as últimas mensagens depois de `messagesChanged`, sem perder o que já foi paginado. */
export async function reload(): Promise<void> {
  const jid = get().jid;
  if (!jid) return;
  if (reloading) {
    reloadAgain = true;
    return;
  }
  reloading = true;
  const gen = generation;
  try {
    // Relê também as páginas antigas já abertas (até um teto), para que reação ou edição numa
    // mensagem mais acima apareça sem reabrir a conversa.
    const limit = Math.min(Math.max(get().messages.length + 40, PAGE + 40), 500);
    const page = await backend.api.listMessages(jid, null, limit);
    if (gen !== generation) return;
    const state = get();
    const r = mergeLatest(state.messages, page);
    // A folga (+40) é para as novas no fim; mensagens mais antigas que a primeira carregada não
    // entram por aqui (isso é da paginação): entrar em cima mexia a rolagem a cada download.
    const first = state.messages[0];
    if (first && !r.gap) {
      const at = r.messages.findIndex((m) => m.key.id === first.key.id && m.key.fromMe === first.key.fromMe);
      if (at > 0) r.messages = r.messages.slice(at);
    }
    if (r.messages === state.messages) return;
    // Quem acabou de mandar mensagem parou de digitar, mesmo que o "idle" não chegue.
    const known = new Set(state.messages.map((m) => m.key.id));
    const activity = { ...state.activity };
    for (const m of r.messages) if (!known.has(m.key.id)) delete activity[bareJid(m.sender)];
    set({
      messages: r.messages,
      hasMore: r.gap || (page.length >= limit && state.hasMore),
      activity,
      unseen: state.atEnd ? 0 : state.unseen + r.incoming,
      toEnd: r.ours && pendingOwnScroll ? state.toEnd + 1 : state.toEnd,
    });
    if (r.ours) pendingOwnScroll = false;
    learnOwnJid(r.messages);
    // Só conta como lida com a conversa aberta E a janela em foco; minimizada ou atrás de outra
    // janela, fica não lida e o backend notifica (ao voltar, `backend.ts` marca como lida).
    if (r.incoming && state.atEnd && windowIsActive()) void backend.api.markRead(jid).catch(() => undefined);
  } catch (e) {
    console.warn("emberzap: falha ao recarregar mensagens", e);
  } finally {
    reloading = false;
    if (reloadAgain) {
      reloadAgain = false;
      void reload();
    }
  }
}

export async function loadOlder(): Promise<boolean> {
  const { jid, messages, hasMore, loadingOlder } = get();
  const first = messages[0];
  if (!jid || !hasMore || loadingOlder || !first) return false;
  const gen = generation;
  set({ loadingOlder: true });
  try {
    const older = await backend.api.listMessages(jid, first.key, OLDER_PAGE);
    if (gen !== generation) return false;
    set({ messages: mergeOlder(older, get().messages), hasMore: older.length >= OLDER_PAGE, loadingOlder: false });
    learnOwnJid(older);
    return older.length > 0;
  } catch (e) {
    if (gen === generation) set({ loadingOlder: false, hasMore: false });
    console.warn("emberzap: falha ao carregar mensagens antigas", e);
    return false;
  }
}

/** Rola até uma mensagem (citação, busca), carregando páginas antigas se preciso. */
export async function jumpTo(id: string): Promise<void> {
  for (let i = 0; i < 15; i++) {
    if (get().messages.some((m) => m.key.id === id)) {
      set((s) => ({ jump: { id, n: (s.jump?.n ?? 0) + 1 } }));
      highlight(id);
      return;
    }
    if (!(await loadOlder())) break;
  }
  toast("A mensagem original não está mais disponível.");
}

export function highlight(id: string) {
  if (highlightTimer) clearTimeout(highlightTimer);
  set({ highlightId: id });
  highlightTimer = setTimeout(() => set({ highlightId: null }), HIGHLIGHT_MS);
}

let pendingOwnScroll = false;
/** Depois de enviar: a próxima recarga que trouxer mensagem nossa leva ao fim. */
export function expectOwnMessage() {
  pendingOwnScroll = true;
  set((s) => ({ toEnd: s.toEnd + 1 }));
}

function pruneActivity() {
  if (activityTimer) clearTimeout(activityTimer);
  activityTimer = null;
  const now = Date.now();
  const activity = Object.fromEntries(Object.entries(get().activity).filter(([, a]) => now - a.at < ACTIVITY_TTL_MS));
  set({ activity });
  const oldest = Math.min(...Object.values(activity).map((a) => a.at));
  if (Number.isFinite(oldest)) activityTimer = setTimeout(pruneActivity, ACTIVITY_TTL_MS - (now - oldest) + 50);
}

function patchMedia(key: MessageKey, patch: { localPath: string; localUrl: string }) {
  set((s) => ({
    messages: s.messages.map((m) =>
      m.key.id === key.id && m.content.type === "media" ? { ...m, content: { type: "media", media: { ...m.content.media, ...patch } } } : m,
    ),
  }));
}

function clearDownload(id: string) {
  const t = downloadTimers.get(id);
  if (t) clearTimeout(t);
  downloadTimers.delete(id);
  set((s) => {
    const downloads = { ...s.downloads };
    delete downloads[id];
    return { downloads };
  });
}

/** Downloads que a linha do tempo pede sozinha (regra de download automático), no máx. 3 por vez. */
const queue = new DownloadQueue((key) => void startDownload(key), 3);

/** Mensagens com mídia que estão na tela e a regra deixa baixar (ver `Timeline`). */
export function requestVisibleDownloads(keys: MessageKey[]): void {
  queue.setVisible(keys.filter((k) => k.chat === get().jid));
}

/** Baixa se ainda não tem o arquivo nem está baixando. `retryFailed`: tenta de novo o que falhou. */
export function ensureDownloaded(key: MessageKey, retryFailed = false): void {
  const s = get();
  const state = s.downloads[key.id];
  if (state?.state === "loading" || (state?.state === "failed" && !retryFailed)) return;
  const m = s.messages.find((x) => x.key.id === key.id);
  if (!m || m.content.type !== "media" || m.content.media.localUrl) return;
  void download(key);
}

/** Pedido explícito (clique): sai da fila automática e começa já. */
export async function download(key: MessageKey, thenPlay = false): Promise<void> {
  queue.markStarted(key);
  if (thenPlay) playAfterDownload.add(key.id);
  if (get().downloads[key.id]?.state === "loading") return;
  return startDownload(key);
}

async function startDownload(key: MessageKey): Promise<void> {
  set((s) => ({ downloads: { ...s.downloads, [key.id]: { state: "loading" } } }));
  const t = downloadTimers.get(key.id);
  if (t) clearTimeout(t);
  downloadTimers.set(
    key.id,
    setTimeout(() => fail(key.id, "O download demorou demais."), DOWNLOAD_TIMEOUT_MS),
  );
  try {
    await backend.api.downloadMedia(key);
  } catch (e) {
    fail(key.id, errorMessage(e));
  }
}

function fail(id: string, message: string) {
  const jid = get().jid;
  if (jid) queue.finish({ chat: jid, id, fromMe: false });
  const t = downloadTimers.get(id);
  if (t) clearTimeout(t);
  downloadTimers.delete(id);
  playAfterDownload.delete(id);
  set((s) => ({ downloads: { ...s.downloads, [id]: { state: "failed", message } } }));
}

export function handleBackendEvent(e: BackendEvent) {
  const { jid } = get();
  if (!jid) return;
  switch (e.type) {
    case "messagesChanged":
      if (e.chat === jid) {
        void reload();
        void loadPinned(jid);
      }
      break;
    case "activity":
      if (e.chat !== jid) break;
      set((s) => {
        const activity = { ...s.activity };
        const who = bareJid(e.participant);
        if (e.activity === "idle") delete activity[who];
        else activity[who] = { activity: e.activity, at: Date.now() };
        return { activity };
      });
      pruneActivity();
      break;
    case "presence":
      if (bareJid(e.jid) !== jid) break;
      set((s) => ({ presence: { online: e.online, lastSeen: e.lastSeen ?? s.presence?.lastSeen ?? null } }));
      break;
    case "mediaDownloaded":
      if (e.key.chat !== jid) break;
      queue.finish(e.key);
      clearDownload(e.key.id);
      patchMedia(e.key, { localPath: e.localPath, localUrl: e.localUrl });
      if (playAfterDownload.delete(e.key.id)) {
        // Clicou no play de um áudio ainda não baixado: conta como ouvido quando começa.
        const played = get().messages.find((m) => m.key.id === e.key.id);
        if (played) markHeard(played);
        void backend.api.audioPlay(e.localPath).catch((err) => toast.error("Não deu para tocar o áudio", { description: errorMessage(err) }));
      }
      break;
    case "mediaFailed":
      if (e.key.chat === jid) fail(e.key.id, e.message);
      break;
    case "contactsChanged":
    case "chatsChanged":
      if (e.type === "contactsChanged") void loadContacts();
      void backend.api
        .getChat(jid)
        .then((chat) => get().jid === jid && chat && set({ chat }))
        .catch(() => undefined);
      break;
    case "account":
      set({ ownJid: bareJid(e.account.jid) });
      break;
    default:
      break;
  }
}

const LEVELS_KEPT = 48;

export function handleAudioEvent(e: AudioEvent) {
  if (e.type === "playback") {
    const prev = get().playback;
    set({ playback: e.state });
    // Outro áudio começou no lugar do som da figurinha: ela volta a ficar muda.
    const sticker = get().stickerSound;
    if (sticker && e.state.playing && e.state.path !== sticker.path) stopStickerLoop();
    if (playbackEnded(prev, e.state)) {
      if (stickerLoop && e.state.path === stickerLoop.path && stickerLoop.left > 0) {
        stickerLoop.left -= 1;
        void backend.api.audioPlay(stickerLoop.path).catch(() => stopStickerLoop());
      } else {
        stopStickerLoop();
        playNextVoice(e.state);
      }
    }
    return;
  }
  if (!get().recording) return;
  // Nível em 0–1; se o backend mandar em porcentagem, normaliza.
  const level = e.level > 1 ? e.level / 100 : Math.max(0, e.level);
  set((s) => {
    const levels = [...(s.recording?.levels ?? []), level].slice(-LEVELS_KEPT);
    return { recording: { starting: false, level, elapsedMs: e.elapsedMs, levels } };
  });
}

/** Som da figurinha tocando: o arquivo e quantas repetições faltam (o WhatsApp toca 3 vezes). */
let stickerLoop: { path: string; left: number } | null = null;

function stopStickerLoop() {
  stickerLoop = null;
  if (get().stickerSound) set({ stickerSound: null });
}

/** Toca o som da figurinha (baixa na primeira vez) três vezes; tocar de novo enquanto toca para. */
export async function playStickerSound(key: MessageKey): Promise<void> {
  const { api } = backend;
  const current = get().stickerSound;
  if (current) {
    const same = current.id === key.id;
    const playing = get().playback;
    stopStickerLoop();
    if (playing?.playing && playing.path === current.path) await api.audioToggle();
    // A mesma figurinha: o clique só silencia. Outra: troca para o som dela.
    if (same) return;
  }
  try {
    const path = await api.stickerAudio(key);
    stickerLoop = { path, left: 2 };
    set({ stickerSound: { id: key.id, path } });
    await api.audioPlay(path);
  } catch (e) {
    stopStickerLoop();
    toast.error("Não deu para tocar o som da figurinha", { description: errorMessage(e) });
  }
}

/** Um áudio de voz terminou: começa o seguinte da sequência, na mesma velocidade. */
function playNextVoice(ended: PlaybackState) {
  const next = ended.path ? nextVoiceAfter(get().messages, ended.path) : null;
  if (!next || next.content.type !== "media") return;
  markHeard(next);
  const path = next.content.media.localPath;
  const fail = (err: unknown) => toast.error("Não deu para tocar o próximo áudio", { description: errorMessage(err) });
  if (!path) {
    void download(next.key, true);
    return;
  }
  const { api } = backend;
  api
    .audioPlay(path)
    .then(() => (ended.speed !== 1 ? api.audioSpeed(ended.speed) : undefined))
    .catch(fail);
}

/** Áudio tocado: o microfone fica azul na hora e, se for voz recebida, o backend grava
 *  "reproduzida" (continua azul ao reabrir a conversa) e avisa quem enviou. */
export function markHeard(message: Message) {
  const id = message.key.id;
  if (!get().heard[id]) set((s) => ({ heard: { ...s.heard, [id]: true } }));
  const voice = message.content.type === "media" && message.content.media.kind === "voice";
  if (voice && !message.key.fromMe && message.status !== "played") {
    backend.api.markPlayed(message.key).catch(() => undefined);
  }
}

/** Tira da lista mensagens apagadas para mim (galeria do álbum), sem esperar a recarga. */
export function dropMessages(ids: readonly string[]) {
  const gone = new Set(ids);
  set((s) => ({ messages: s.messages.filter((m) => !gone.has(m.key.id)) }));
}

export function setRecording(recording: RecordingState | null) {
  set({ recording });
}

export function setAtEnd(atEnd: boolean) {
  if (get().atEnd === atEnd) return;
  set(atEnd ? { atEnd, unseen: 0 } : { atEnd });
}

export function startReply(target: ReplyTarget) {
  set((s) => ({ reply: target, editing: null, focusComposer: s.focusComposer + 1 }));
}

export function startEdit(key: MessageKey, original: string) {
  // Sem as marcas invisíveis das menções (U+2068/U+2069), que não podem voltar no texto editado.
  original = original.replace(/[⁨⁩]/g, "");
  set((s) => ({ editing: { key, original }, reply: null, focusComposer: s.focusComposer + 1 }));
}

export function cancelReply() {
  set({ reply: null });
}

export function cancelEdit() {
  set({ editing: null });
}

export function requestComposerFocus() {
  set((s) => ({ focusComposer: s.focusComposer + 1 }));
}

export function addAttachments(list: Attachment[]) {
  if (list.length) set((s) => ({ attachments: [...s.attachments, ...list.filter((a) => !s.attachments.some((b) => b.path === a.path))] }));
}

export function removeAttachment(id: string) {
  set((s) => {
    const gone = s.attachments.find((a) => a.id === id);
    if (gone?.previewUrl?.startsWith("blob:")) URL.revokeObjectURL(gone.previewUrl);
    return { attachments: s.attachments.filter((a) => a.id !== id) };
  });
}

export function setCaption(id: string, caption: string) {
  set((s) => ({ attachments: s.attachments.map((a) => (a.id === id ? { ...a, caption } : a)) }));
}

export function clearAttachments() {
  for (const a of get().attachments) if (a.previewUrl?.startsWith("blob:")) URL.revokeObjectURL(a.previewUrl);
  set({ attachments: [] });
}

export function setPanel(panel: ChatState["panel"]) {
  set({ panel });
}

/** Entra no modo de seleção (já marcando `id`, se vier). */
export function startSelecting(id?: string) {
  set({ selecting: true, selected: id ? { [id]: true } : {}, reply: null, editing: null });
}

export function toggleSelected(id: string) {
  set((s) => {
    const selected = { ...s.selected };
    if (selected[id]) delete selected[id];
    else selected[id] = true;
    return { selected };
  });
}

export function stopSelecting() {
  set({ selecting: false, selected: {} });
}

/** Troca a estrela localmente (o backend confirma com `messagesChanged`). */
export function patchStarred(ids: readonly string[], starred: boolean) {
  const set_ = new Set(ids);
  set((s) => ({ messages: s.messages.map((m) => (set_.has(m.key.id) && m.starred !== starred ? { ...m, starred } : m)) }));
}

export function setSearchOpen(searchOpen: boolean) {
  set({ searchOpen });
}
