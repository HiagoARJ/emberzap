// Linhas das grades virtualizadas. A grade nunca desenha célula a célula: o virtualizador recebe
// uma lista de LINHAS (cabeçalho de seção ou uma fileira de N células) e só as visíveis viram DOM.

export interface HeaderRow {
  kind: "header";
  key: string;
  label: string;
  section: number;
}

export interface CellsRow<T> {
  kind: "cells";
  key: string;
  items: T[];
  section: number;
}

export type GridRow<T> = HeaderRow | CellsRow<T>;

export interface Section<T> {
  id: string;
  label: string;
  items: readonly T[];
}

export interface SectionRows<T> {
  rows: GridRow<T>[];
  /** Índice da linha de cabeçalho de cada seção (para as abas rolarem até ela). */
  sectionStart: number[];
}

/** Colunas que cabem em `width` com células de `cell` px (mínimo `min`). */
export function columnsFor(width: number, cell: number, min = 1): number {
  return Math.max(min, Math.floor(width / cell));
}

/** Corta uma lista em fileiras de `columns` itens. */
export function chunk<T>(items: readonly T[], columns: number): T[][] {
  const cols = Math.max(1, Math.floor(columns));
  const out: T[][] = [];
  for (let i = 0; i < items.length; i += cols) out.push(items.slice(i, i + cols));
  return out;
}

/** Seções com cabeçalho + fileiras. Seções vazias são puladas (o índice fica -1). */
export function sectionRows<T>(sections: readonly Section<T>[], columns: number, headers = true): SectionRows<T> {
  const rows: GridRow<T>[] = [];
  const sectionStart: number[] = [];
  sections.forEach((s, section) => {
    if (!s.items.length) {
      sectionStart.push(-1);
      return;
    }
    sectionStart.push(rows.length);
    if (headers) rows.push({ kind: "header", key: `h:${s.id}`, label: s.label, section });
    chunk(s.items, columns).forEach((items, i) => rows.push({ kind: "cells", key: `${s.id}:${i}`, items, section }));
  });
  return { rows, sectionStart };
}

/** Seção da linha `index` (para destacar a aba conforme a rolagem). */
export function sectionAt<T>(rows: readonly GridRow<T>[], index: number): number {
  return rows[Math.max(0, Math.min(rows.length - 1, index))]?.section ?? 0;
}

/** Altura de um item no mosaico de GIFs: proporção do original, limitada para não virar fita. */
export function mosaicHeight(width: number, w: number | null, h: number | null, min = 0.5, max = 1.6): number {
  const ratio = w && h && w > 0 && h > 0 ? h / w : 0.75;
  return Math.round(width * Math.min(max, Math.max(min, ratio)));
}
