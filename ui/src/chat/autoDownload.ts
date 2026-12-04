// Download automático de mídia: a regra (override da conversa × padrão × chave geral × limite de
// tamanho) e a fila de downloads pedidos pela interface para o que aparece na tela.
//
//   shouldAutoDownload(media, settings, jid)   // true = pode baixar sem o usuário pedir
//   const q = new DownloadQueue(start, 3);     // no máx. 3 ao mesmo tempo
//   q.setVisible(keys)                         // o que está na tela agora (entra na fila / sai dela)
//   q.finish(key)                              // chegou `mediaDownloaded`/`mediaFailed`
import { DEFAULT_AUTO_DOWNLOAD, type AutoDownloadRules, type Jid, type Media, type MediaKind, type MessageKey, type Settings } from "@/lib/types";

export type AutoDownloadSettings = Pick<Settings, "autoDownloadEnabled" | "autoDownload" | "autoDownloadOverrides">;

/** Tipos com interruptor próprio, na ordem da tela de configurações. */
export const RULE_KINDS: { kind: MediaKind; label: string }[] = [
  { kind: "image", label: "Fotos" },
  { kind: "audio", label: "Áudios" },
  { kind: "voice", label: "Mensagens de voz" },
  { kind: "video", label: "Vídeos" },
  { kind: "gif", label: "GIFs" },
  { kind: "document", label: "Documentos" },
  { kind: "sticker", label: "Figurinhas" },
];

/** Opções do limite por arquivo (MB; 0 = sem limite). */
export const SIZE_LIMITS: { value: number; label: string }[] = [
  { value: 16, label: "16 MB" },
  { value: 50, label: "50 MB" },
  { value: 100, label: "100 MB" },
  { value: 0, label: "Sem limite" },
];

const MB = 1024 * 1024;

/** Sem tamanho conhecido, só estes passam quando há limite (costumam ser pequenos). */
const SMALL_KINDS: ReadonlySet<MediaKind> = new Set(["image", "sticker", "voice"]);

/** Completa regras vindas de um backend/arquivo antigo. */
export function normalizeRules(raw: Partial<AutoDownloadRules> | null | undefined): AutoDownloadRules {
  const r = { ...DEFAULT_AUTO_DOWNLOAD, ...(raw ?? {}) };
  const max = Number(r.maxSizeMb);
  return {
    image: !!r.image,
    audio: !!r.audio,
    voice: !!r.voice,
    video: !!r.video,
    gif: !!r.gif,
    document: !!r.document,
    sticker: !!r.sticker,
    maxSizeMb: Number.isFinite(max) && max > 0 ? Math.round(max) : 0,
  };
}

/** Regras que valem numa conversa. `custom` = a conversa tem regras próprias. */
export function rulesFor(s: AutoDownloadSettings, jid: Jid | null): { rules: AutoDownloadRules; enabled: boolean; custom: boolean } {
  const own = jid ? s.autoDownloadOverrides?.[jid] : undefined;
  // A regra da conversa vence o padrão, inclusive com a chave geral desligada.
  if (own) return { rules: normalizeRules(own), enabled: true, custom: true };
  return { rules: normalizeRules(s.autoDownload), enabled: !!s.autoDownloadEnabled, custom: false };
}

/** A mídia pode ser baixada sozinha nesta conversa? (Já baixada: não há o que fazer.) */
export function shouldAutoDownload(media: Pick<Media, "kind" | "size"> & { localUrl?: string | null }, s: AutoDownloadSettings, jid: Jid | null): boolean {
  if (media.localUrl) return false;
  const { rules, enabled } = rulesFor(s, jid);
  if (!enabled || !rules[media.kind]) return false;
  if (rules.maxSizeMb <= 0) return true;
  if (media.size == null || media.size <= 0) return SMALL_KINDS.has(media.kind);
  return media.size <= rules.maxSizeMb * MB;
}

export const keyId = (k: MessageKey) => `${k.chat}|${k.id}`;

/**
 * Fila de downloads pedidos pela linha do tempo. Cada mensagem é pedida no máximo uma vez
 * (deduplicada pela chave), até `limit` ao mesmo tempo; o que sai da tela antes de começar sai
 * da fila (e volta se reaparecer). Uma vez iniciado, segue até o backend responder.
 */
export class DownloadQueue {
  private pending: MessageKey[] = [];
  private readonly active = new Set<string>();
  private readonly started = new Set<string>();

  constructor(
    private readonly start: (key: MessageKey) => void,
    private readonly limit = 3,
  ) {}

  /** O que está visível agora, na ordem de prioridade (o primeiro sai antes). */
  setVisible(keys: readonly MessageKey[]): void {
    const visible = new Set(keys.map(keyId));
    this.pending = this.pending.filter((k) => visible.has(keyId(k)));
    const queued = new Set(this.pending.map(keyId));
    for (const k of keys) {
      const id = keyId(k);
      if (this.started.has(id) || queued.has(id)) continue;
      queued.add(id);
      this.pending.push(k);
    }
    this.pump();
  }

  /** Download pedido por fora da fila (clique, visualizador): a fila não pede de novo. */
  markStarted(key: MessageKey): void {
    const id = keyId(key);
    this.started.add(id);
    this.pending = this.pending.filter((k) => keyId(k) !== id);
  }

  /** O backend respondeu (baixou ou falhou): libera a vaga. */
  finish(key: MessageKey): void {
    if (this.active.delete(keyId(key))) this.pump();
  }

  reset(): void {
    this.pending = [];
    this.active.clear();
    this.started.clear();
  }

  get activeCount(): number {
    return this.active.size;
  }

  get pendingIds(): string[] {
    return this.pending.map((k) => k.id);
  }

  private pump(): void {
    while (this.active.size < this.limit && this.pending.length) {
      const k = this.pending.shift()!;
      const id = keyId(k);
      this.active.add(id);
      this.started.add(id);
      this.start(k);
    }
  }
}
