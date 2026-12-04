import { describe, expect, it } from "vitest";
import type { GalleryItem } from "@/lib/types";
import {
  appendPage,
  docBadge,
  domainOf,
  effectiveSort,
  gridColumns,
  gridRows,
  groupByMonth,
  hrefOf,
  itemId,
  listRows,
  monthLabel,
  pruneSelection,
  selectedItems,
  selectionLabel,
  selectRange,
  toggleSelection,
} from "./model";

const ts = (y: number, m: number, d: number) => Math.floor(new Date(y, m - 1, d, 12).getTime() / 1000);
const NOW = new Date(2026, 10, 18, 15); // 18/11/2026

function item(id: string, timestamp: number, chat = "c@s.whatsapp.net"): GalleryItem {
  return { key: { chat, id, fromMe: false }, chatName: "C", senderName: "Ana", timestamp, media: null, url: null, text: null };
}

describe("meses", () => {
  it("rótulos: este mês, mês do ano, mês de outro ano", () => {
    expect(monthLabel(ts(2026, 11, 2), NOW)).toBe("Este mês");
    expect(monthLabel(ts(2026, 10, 31), NOW)).toBe("Outubro");
    expect(monthLabel(ts(2026, 3, 1), NOW)).toBe("Março");
    expect(monthLabel(ts(2025, 10, 5), NOW)).toBe("Outubro de 2025");
    expect(monthLabel(ts(2025, 11, 20), NOW)).toBe("Novembro de 2025");
  });

  it("agrupa itens consecutivos do mesmo mês, nas duas ordens", () => {
    const desc = [item("a", ts(2026, 11, 10)), item("b", ts(2026, 11, 1)), item("c", ts(2026, 10, 30)), item("d", ts(2025, 10, 30))];
    const g = groupByMonth(desc, NOW);
    expect(g.map((x) => [x.label, x.start, x.count])).toEqual([
      ["Este mês", 0, 2],
      ["Outubro", 2, 1],
      ["Outubro de 2025", 3, 1],
    ]);
    const asc = [...desc].reverse();
    expect(groupByMonth(asc, NOW).map((x) => x.label)).toEqual(["Outubro de 2025", "Outubro", "Este mês"]);
    expect(groupByMonth([], NOW)).toEqual([]);
  });

  it("linhas da grade: cabeçalho por mês e quadrados em linhas de N colunas", () => {
    const items = [...Array.from({ length: 7 }, (_, i) => item(`n${i}`, ts(2026, 11, 15 - i))), ...Array.from({ length: 3 }, (_, i) => item(`o${i}`, ts(2026, 10, 20 - i)))];
    const rows = gridRows(groupByMonth(items, NOW), 5);
    expect(rows.map((r) => (r.kind === "header" ? r.label : `${r.start}+${r.count}`))).toEqual(["Este mês", "0+5", "5+2", "Outubro", "7+3"]);
    expect(new Set(rows.map((r) => r.key)).size).toBe(rows.length);
  });

  it("listas: com e sem separadores", () => {
    const items = [item("a", ts(2026, 11, 2)), item("b", ts(2026, 9, 2))];
    expect(listRows(items, true, NOW).map((r) => r.kind)).toEqual(["header", "item", "header", "item"]);
    expect(listRows(items, false, NOW).map((r) => r.kind)).toEqual(["item", "item"]);
  });

  it("colunas: ~5 a 1440 px de janela, mínimo 2", () => {
    expect(gridColumns(1360)).toBe(5);
    expect(gridColumns(1000)).toBe(4);
    expect(gridColumns(320)).toBe(2);
    expect(gridColumns(0)).toBe(2);
  });
});

describe("seleção", () => {
  const items = Array.from({ length: 6 }, (_, i) => item(`m${i}`, ts(2026, 11, 10 - i)));
  const id = (i: number) => itemId(items[i]!.key);

  it("alterna um item", () => {
    const a = toggleSelection(new Set(), id(1));
    expect([...a]).toEqual([id(1)]);
    expect(toggleSelection(a, id(1)).size).toBe(0);
  });

  it("shift: intervalo a partir da âncora, nos dois sentidos, somando", () => {
    const base = new Set([id(0)]);
    expect([...selectRange(base, items, 1, 3)].sort()).toEqual([id(0), id(1), id(2), id(3)].sort());
    expect([...selectRange(new Set(), items, 4, 2)].sort()).toEqual([id(2), id(3), id(4)].sort());
    expect([...selectRange(new Set(), items, null, 5)]).toEqual([id(5)]);
  });

  it("descarta o que saiu da lista e mantém a mesma referência se nada mudou", () => {
    const sel = new Set([id(0), id(2)]);
    expect(pruneSelection(sel, items)).toBe(sel);
    const pruned = pruneSelection(sel, items.slice(1));
    expect([...pruned]).toEqual([id(2)]);
    expect(selectedItems(pruned, items).map((i) => i.key.id)).toEqual(["m2"]);
  });

  it("mesmo id em conversas diferentes são itens diferentes", () => {
    expect(itemId(item("x", 1, "a@g.us").key)).not.toBe(itemId(item("x", 1, "b@g.us").key));
  });

  it("contador", () => {
    expect(selectionLabel(0)).toBe("Selecione itens");
    expect(selectionLabel(1)).toBe("1 selecionado");
    expect(selectionLabel(12)).toBe("12 selecionados");
  });
});

describe("paginação e utilidades", () => {
  it("junta páginas sem repetir", () => {
    const a = [item("1", 3), item("2", 2)];
    const merged = appendPage(a, [item("2", 2), item("3", 1)]);
    expect(merged.map((i) => i.key.id)).toEqual(["1", "2", "3"]);
  });

  it("'Maiores' só vale em Documentos", () => {
    expect(effectiveSort("documents", "largest")).toBe("largest");
    expect(effectiveSort("media", "largest")).toBe("newest");
    expect(effectiveSort("links", "oldest")).toBe("oldest");
  });

  it("ícone de documento pela extensão ou pelo MIME", () => {
    expect(docBadge("Ata.pdf", "application/octet-stream")).toEqual({ ext: "PDF", color: "#e5484d" });
    expect(docBadge("Planilha.XLSX", "").ext).toBe("XLSX");
    expect(docBadge(null, "application/zip").ext).toBe("ZIP");
    expect(docBadge(null, "application/vnd.openxmlformats-officedocument.wordprocessingml.document").ext).toBe("ARQ");
  });

  it("links: domínio e endereço abrível", () => {
    expect(domainOf("https://www.youtube.com/watch?v=1")).toBe("youtube.com");
    expect(domainOf("www.receitas.com.br/bolo")).toBe("receitas.com.br");
    expect(hrefOf("www.receitas.com.br/bolo")).toBe("https://www.receitas.com.br/bolo");
    expect(hrefOf("http://x.com")).toBe("http://x.com");
  });
});
