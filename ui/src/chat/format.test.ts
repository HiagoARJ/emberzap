import { describe, expect, it } from "vitest";
import { isEmojiOnly, parseInline, parseMessage, plain, type Span, type Style } from "./format";

const PLAIN: Style = { bold: false, italic: false, strike: false, mono: false };
const BOLD: Style = { ...PLAIN, bold: true };
const ITALIC: Style = { ...PLAIN, italic: true };
const STRIKE: Style = { ...PLAIN, strike: true };
const MONO: Style = { ...PLAIN, mono: true };
const span = (text: string, style: Style): Span => ({ text, style });

describe("parseInline", () => {
  it("marcadores simples", () => {
    expect(parseInline("um *dois* três")).toEqual([span("um ", PLAIN), span("dois", BOLD), span(" três", PLAIN)]);
    expect(parseInline("_oi_")).toEqual([span("oi", ITALIC)]);
    expect(parseInline("~riscado~")).toEqual([span("riscado", STRIKE)]);
    expect(parseInline("`x = 1`")).toEqual([span("x = 1", MONO)]);
  });

  it("marcadores aninhados", () => {
    expect(parseInline("*a _b_ c*")).toEqual([span("a ", BOLD), span("b", { ...BOLD, italic: true }), span(" c", BOLD)]);
  });

  it("exige fronteira de palavra", () => {
    expect(parseInline("snake_case_name")).toEqual([span("snake_case_name", PLAIN)]);
    expect(parseInline("2*3*4")).toEqual([span("2*3*4", PLAIN)]);
    expect(parseInline("* não *")).toEqual([span("* não *", PLAIN)]);
    expect(parseInline("**")).toEqual([span("**", PLAIN)]);
    expect(parseInline("*aberto")).toEqual([span("*aberto", PLAIN)]);
    expect(parseInline("(*ok*)")).toEqual([span("(", PLAIN), span("ok", BOLD), span(")", PLAIN)]);
  });

  it("não atravessa linhas", () => {
    expect(parseInline("*um\ndois*")).toEqual([span("*um\ndois*", PLAIN)]);
  });

  it("código é literal", () => {
    expect(parseInline("```a *b*```")).toEqual([span("a *b*", MONO)]);
    expect(parseInline("veja `*x*` aqui")).toEqual([span("veja ", PLAIN), span("*x*", MONO), span(" aqui", PLAIN)]);
  });

  it("detecta e protege links", () => {
    let s = parseInline("abre https://ex.com/a_b_c.");
    expect(s).toHaveLength(3);
    expect(s[1]).toEqual({ text: "https://ex.com/a_b_c", style: PLAIN, link: "https://ex.com/a_b_c" });
    expect(s[2]!.text).toBe(".");

    s = parseInline("site www.site.com.br, ok");
    expect(s[1]!.link).toBe("https://www.site.com.br");

    s = parseInline("(ver https://x.com/a)");
    expect(s[1]!.text).toBe("https://x.com/a");
    expect(s[2]!.text).toBe(")");

    s = parseInline("https://pt.wikipedia.org/wiki/Rust_(linguagem)");
    expect(s).toHaveLength(1);
    expect(s[0]!.link).toBeDefined();
  });

  it("link em negrito", () => {
    const s = parseInline("*https://x.com*");
    expect(s).toHaveLength(1);
    expect(s[0]!.style.bold).toBe(true);
    expect(s[0]!.link).toBe("https://x.com");
  });

  it("não é link", () => {
    expect(parseInline("email@www.com").every((s) => !s.link)).toBe(true);
    expect(parseInline("http://").every((s) => !s.link)).toBe(true);
  });

  it("emoji não quebra os índices", () => {
    expect(parseInline("😀 *oi* 🇧🇷")).toEqual([span("😀 ", PLAIN), span("oi", BOLD), span(" 🇧🇷", PLAIN)]);
  });

  it("texto puro sem marcadores", () => {
    expect(plain(parseInline("*a* _b_ c"))).toBe("a b c");
  });
});

describe("parseMessage", () => {
  it("parágrafo com várias linhas", () => {
    const b = parseMessage("oi\n\n*tchau*");
    expect(b).toEqual([{ type: "para", lines: [[span("oi", PLAIN)], [], [span("tchau", BOLD)]] }]);
  });

  it("listas com marcador e numeradas", () => {
    const b = parseMessage("compras:\n- pão\n- *leite*\n1. um\n2. dois");
    expect(b.map((x) => x.type)).toEqual(["para", "list", "list"]);
    const bullets = b[1] as Extract<(typeof b)[number], { type: "list" }>;
    expect(bullets.ordered).toBe(false);
    expect(bullets.items.map((i) => i.marker)).toEqual(["•", "•"]);
    expect(bullets.items[1]!.spans).toEqual([span("leite", BOLD)]);
    const numbered = b[2] as Extract<(typeof b)[number], { type: "list" }>;
    expect(numbered.ordered).toBe(true);
    expect(numbered.items.map((i) => i.marker)).toEqual(["1.", "2."]);
  });

  it("asterisco com espaço é marcador de lista, não negrito", () => {
    const b = parseMessage("* item");
    expect(b[0]).toEqual({ type: "list", ordered: false, items: [{ marker: "•", spans: [span("item", PLAIN)] }] });
  });

  it("citação", () => {
    const b = parseMessage("> disse _isso_\n> e aquilo\nresposta");
    expect(b[0]).toEqual({ type: "quote", lines: [[span("disse ", PLAIN), span("isso", ITALIC)], [span("e aquilo", PLAIN)]] });
    expect(b[1]!.type).toBe("para");
    expect(parseMessage(">sem espaço")[0]!.type).toBe("para");
  });

  it("bloco de código de várias linhas", () => {
    const b = parseMessage("veja:\n```\nfn main() {\n  *x*\n}\n```\nfim");
    expect(b).toEqual([
      { type: "para", lines: [[span("veja:", PLAIN)]] },
      { type: "pre", text: "fn main() {\n  *x*\n}" },
      { type: "para", lines: [[span("fim", PLAIN)]] },
    ]);
  });

  it("bloco de uma linha fica em linha", () => {
    expect(parseMessage("usa ```npm i``` aí")).toEqual([{ type: "para", lines: [[span("usa ", PLAIN), span("npm i", MONO), span(" aí", PLAIN)]] }]);
  });

  it("crases sem fechamento ficam como texto", () => {
    expect(parseMessage("```\nabc")).toEqual([{ type: "para", lines: [[span("```", PLAIN)], [span("abc", PLAIN)]] }]);
  });
});

describe("isEmojiOnly", () => {
  it("reconhece até três emoji", () => {
    expect(isEmojiOnly("😂")).toBe(true);
    expect(isEmojiOnly("👍🏽❤️")).toBe(true);
    expect(isEmojiOnly("👨‍👩‍👧")).toBe(true);
    expect(isEmojiOnly("🇧🇷🇵🇹")).toBe(true);
    expect(isEmojiOnly(" 🎉 🎉 ")).toBe(true);
    expect(isEmojiOnly("1️⃣")).toBe(true);
  });

  it("recusa o resto", () => {
    expect(isEmojiOnly("😂😂😂😂")).toBe(false);
    expect(isEmojiOnly("oi 😂")).toBe(false);
    expect(isEmojiOnly("")).toBe(false);
    expect(isEmojiOnly("123")).toBe(false);
    expect(isEmojiOnly("#")).toBe(false);
  });
});
