// Lógica pura da galeria "Mídia" (sem DOM, sem React): identidade dos itens, separadores por mês,
// linhas da grade virtualizada, seleção, ícone de documento e endereço de link. Testado em
// `model.test.ts`.
import type { GalleryItem, GalleryQuery, MediaTab, MessageKey } from "@/lib/types";

/* ---------------------------------------------------------------------------------------------
   Identidade
   --------------------------------------------------------------------------------------------- */

/** Chave estável de um item: o id da mensagem só é único dentro da conversa. */
export const itemId = (k: MessageKey): string => `${k.chat}\u0001${k.id}\u0001${k.fromMe ? 1 : 0}`;

/** Junta uma página nova às já carregadas, sem repetir (a paginação pode se sobrepor). */
export function appendPage(items: readonly GalleryItem[], page: readonly GalleryItem[]): GalleryItem[] {
  if (!items.length) return dedupe(page);
  const seen = new Set(items.map((i) => itemId(i.key)));
  const out = items.slice();
  for (const it of page) {
    const id = itemId(it.key);
    if (seen.has(id)) continue;
    seen.add(id);
    out.push(it);
  }
  return out;
}

function dedupe(page: readonly GalleryItem[]): GalleryItem[] {
  const seen = new Set<string>();
  return page.filter((it) => {
    const id = itemId(it.key);
    if (seen.has(id)) return false;
    seen.add(id);
    return true;
  });
}

/** "Maiores" só existe em Documentos; nas outras abas vira "Mais recentes". */
export function effectiveSort(tab: MediaTab, sort: GalleryQuery["sort"]): GalleryQuery["sort"] {
  return sort === "largest" && tab !== "documents" ? "newest" : sort;
}

/* ---------------------------------------------------------------------------------------------
   Meses
   --------------------------------------------------------------------------------------------- */

const MONTHS = ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro"];

/** Número do mês desde o ano 0 (hora local), para comparar e agrupar. */
export function monthIndex(ts: number): number {
  const d = new Date(ts * 1000);
  return d.getFullYear() * 12 + d.getMonth();
}

/** "Este mês" | "Outubro" (mesmo ano) | "Outubro de 2025". */
export function monthLabel(ts: number, now: Date = new Date()): string {
  const d = new Date(ts * 1000);
  if (d.getFullYear() === now.getFullYear() && d.getMonth() === now.getMonth()) return "Este mês";
  const name = MONTHS[d.getMonth()]!;
  return d.getFullYear() === now.getFullYear() ? name : `${name} de ${d.getFullYear()}`;
}

export interface MonthGroup {
  key: number;
  label: string;
  /** Índice do primeiro item do mês em `items`. */
  start: number;
  count: number;
}

/** Itens consecutivos do mesmo mês viram um grupo (vale para "mais recentes" e "mais antigas"). */
export function groupByMonth(items: readonly Pick<GalleryItem, "timestamp">[], now: Date = new Date()): MonthGroup[] {
  const groups: MonthGroup[] = [];
  let current: MonthGroup | null = null;
  for (let i = 0; i < items.length; i++) {
    const ts = items[i]!.timestamp;
    const key = monthIndex(ts);
    if (!current || current.key !== key) {
      current = { key, label: monthLabel(ts, now), start: i, count: 0 };
      groups.push(current);
    }
    current.count++;
  }
  return groups;
}

/* ---------------------------------------------------------------------------------------------
   Linhas virtualizadas
   --------------------------------------------------------------------------------------------- */

export type GridRow =
  | { kind: "header"; key: string; label: string }
  /** Uma linha de quadrados: itens `start` até `start + count - 1`. */
  | { kind: "cells"; key: string; start: number; count: number };

/** Linhas da grade: separador de mês e, debaixo dele, os itens em linhas de `cols`. */
export function gridRows(groups: readonly MonthGroup[], cols: number): GridRow[] {
  const c = Math.max(1, Math.floor(cols));
  const rows: GridRow[] = [];
  for (const g of groups) {
    rows.push({ kind: "header", key: `h${g.key}-${g.start}`, label: g.label });
    for (let s = 0; s < g.count; s += c) {
      const start = g.start + s;
      rows.push({ kind: "cells", key: `r${start}`, start, count: Math.min(c, g.count - s) });
    }
  }
  return rows;
}

export type ListRow = { kind: "header"; key: string; label: string } | { kind: "item"; key: string; index: number };

/** Linhas das listas (Documentos, Links). Sem separadores quando a ordem é por tamanho. */
export function listRows(items: readonly GalleryItem[], withHeaders: boolean, now: Date = new Date()): ListRow[] {
  const rows: ListRow[] = [];
  if (!withHeaders) {
    for (let i = 0; i < items.length; i++) rows.push({ kind: "item", key: itemId(items[i]!.key), index: i });
    return rows;
  }
  for (const g of groupByMonth(items, now)) {
    rows.push({ kind: "header", key: `h${g.key}-${g.start}`, label: g.label });
    for (let i = g.start; i < g.start + g.count; i++) rows.push({ kind: "item", key: itemId(items[i]!.key), index: i });
  }
  return rows;
}

/** Colunas da grade pela largura: ~5 a 1440 px de janela, nunca menos de 2. */
export function gridColumns(width: number): number {
  return Math.max(2, Math.ceil(width / 300));
}

/* ---------------------------------------------------------------------------------------------
   Seleção
   --------------------------------------------------------------------------------------------- */

export type Selection = ReadonlySet<string>;

export function toggleSelection(sel: Selection, id: string): Set<string> {
  const next = new Set(sel);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  return next;
}

/**
 * Shift+clique: marca do item-âncora até o clicado (inclusive), somando à seleção. Sem âncora
 * válida, só alterna o clicado.
 */
export function selectRange(sel: Selection, items: readonly GalleryItem[], anchor: number | null, index: number): Set<string> {
  if (anchor == null || anchor < 0 || anchor >= items.length) return toggleSelection(sel, itemId(items[index]!.key));
  const next = new Set(sel);
  const [a, b] = anchor < index ? [anchor, index] : [index, anchor];
  for (let i = a; i <= b; i++) next.add(itemId(items[i]!.key));
  return next;
}

/** Descarta da seleção o que não está mais carregado (apagado, outra busca). */
export function pruneSelection(sel: Selection, items: readonly GalleryItem[]): Set<string> {
  if (!sel.size) return sel as Set<string>;
  const live = new Set(items.map((i) => itemId(i.key)));
  const next = new Set<string>();
  for (const id of sel) if (live.has(id)) next.add(id);
  return next.size === sel.size ? (sel as Set<string>) : next;
}

export function selectedItems(sel: Selection, items: readonly GalleryItem[]): GalleryItem[] {
  if (!sel.size) return [];
  return items.filter((i) => sel.has(itemId(i.key)));
}

/** Contador da barra de seleção. */
export function selectionLabel(n: number): string {
  return n === 0 ? "Selecione itens" : n === 1 ? "1 selecionado" : `${n} selecionados`;
}

/* ---------------------------------------------------------------------------------------------
   Documentos
   --------------------------------------------------------------------------------------------- */

export interface DocBadge {
  /** Rótulo curto no ícone: "PDF", "DOCX"… */
  ext: string;
  color: string;
}

const DOC_COLORS: [RegExp, string][] = [
  [/^pdf$/, "#e5484d"],
  [/^(docx?|odt|rtf|txt|md)$/, "#3e7bfa"],
  [/^(xlsx?|ods|csv)$/, "#1d9e5f"],
  [/^(pptx?|odp|key)$/, "#f0703a"],
  [/^(zip|rar|7z|tar|gz)$/, "#8a7556"],
  [/^(apk|exe|msi)$/, "#7f66ff"],
  [/^(mp3|wav|ogg|m4a|flac)$/, "#d1458f"],
];

/** Extensão pelo nome do arquivo (ou pelo tipo MIME) e a cor do ícone. */
export function docBadge(fileName: string | null, mime: string): DocBadge {
  const fromName = fileName && /\.([a-z0-9]{1,6})$/i.exec(fileName)?.[1];
  const fromMime = /\/(?:x-)?([a-z0-9]+)$/i.exec(mime)?.[1];
  const ext = (fromName || (fromMime && fromMime.length <= 5 ? fromMime : "") || "").toLowerCase();
  const color = DOC_COLORS.find(([re]) => re.test(ext))?.[1] ?? "#6b7c85";
  return { ext: ext ? ext.toUpperCase().slice(0, 4) : "ARQ", color };
}

/* ---------------------------------------------------------------------------------------------
   Links
   --------------------------------------------------------------------------------------------- */

/** Endereço abrível: "www.x.com" ganha "https://". */
export function hrefOf(url: string): string {
  return /^[a-z][a-z0-9+.-]*:/i.test(url) ? url : `https://${url}`;
}

/** "pt.wikipedia.org" (sem "www."). */
export function domainOf(url: string): string {
  const m = /^(?:[a-z][a-z0-9+.-]*:\/\/)?([^/?#:]+)/i.exec(url.trim());
  return (m?.[1] ?? url).replace(/^www\./i, "").toLowerCase();
}
