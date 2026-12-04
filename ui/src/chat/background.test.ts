import { describe, expect, it } from "vitest";
import { DEFAULT_CHAT_BACKGROUND, DEFAULT_SETTINGS, type ChatBackground } from "@/lib/types";
import {
  BACKGROUND_PRESETS,
  BLUR_MAX,
  DIM_MAX,
  backgroundFill,
  backgroundKey,
  normalizeAngle,
  normalizeBackground,
  normalizeHex,
  resolveChatBackground,
  sameLook,
} from "./background";

const bg = (p: Partial<ChatBackground>): ChatBackground => ({ ...DEFAULT_CHAT_BACKGROUND, ...p });

describe("resolução do fundo", () => {
  const dark = bg({ kind: "solid", color: "#0f1729" });
  const light = bg({ kind: "solid", color: "#e6dccb" });
  const own = bg({ kind: "gradient", color: "#112233", color2: "#445566", angle: 90 });
  const settings = { ...DEFAULT_SETTINGS, chatBackgroundDark: dark, chatBackgroundLight: light, chatBackgroundOverrides: { "a@s.whatsapp.net": own } };

  it("override da conversa vence o padrão, nos dois temas", () => {
    expect(resolveChatBackground(settings, "a@s.whatsapp.net", "dark")).toEqual(own);
    expect(resolveChatBackground(settings, "a@s.whatsapp.net", "light")).toEqual(own);
  });

  it("sem override, usa o padrão do tema atual", () => {
    expect(resolveChatBackground(settings, "b@s.whatsapp.net", "dark")).toEqual(dark);
    expect(resolveChatBackground(settings, "b@s.whatsapp.net", "light")).toEqual(light);
    expect(resolveChatBackground(settings, null, "light")).toEqual(light);
  });

  it("configuração vazia cai no padrão", () => {
    expect(resolveChatBackground(DEFAULT_SETTINGS, "x@g.us", "dark")).toEqual(DEFAULT_CHAT_BACKGROUND);
    // Configuração antiga sem os campos novos.
    const old = { chatBackgroundDark: undefined, chatBackgroundLight: undefined, chatBackgroundOverrides: undefined } as never;
    expect(resolveChatBackground(old, "x@g.us", "dark")).toEqual(DEFAULT_CHAT_BACKGROUND);
  });
});

describe("validação", () => {
  it("cores", () => {
    expect(normalizeHex("#AbCdEf")).toBe("#abcdef");
    expect(normalizeHex("abc")).toBe("#aabbcc");
    expect(normalizeHex(" #123456 ")).toBe("#123456");
    expect(normalizeHex("#12345")).toBeNull();
    expect(normalizeHex("red")).toBeNull();
    expect(normalizeHex("rgb(0,0,0)")).toBeNull();
    expect(normalizeHex(null)).toBeNull();
  });

  it("limites de escurecer, desfoque e ângulo", () => {
    const n = normalizeBackground(bg({ kind: "image", imagePath: "C:\\x.jpg", dim: 300, blur: -4, angle: -90 }));
    expect(n.dim).toBe(DIM_MAX);
    expect(n.blur).toBe(0);
    expect(n.angle).toBe(270);
    expect(normalizeBackground(bg({ blur: 99.6 })).blur).toBe(BLUR_MAX);
    expect(normalizeBackground(bg({ dim: Number.NaN })).dim).toBe(0);
    expect(normalizeAngle(720)).toBe(0);
    expect(normalizeAngle(45.4)).toBe(45);
  });

  it("tipo coerente com os dados", () => {
    expect(normalizeBackground(bg({ kind: "solid", color: "nada" })).kind).toBe("default");
    expect(normalizeBackground(bg({ kind: "gradient", color: "#111111", color2: null })).kind).toBe("solid");
    expect(normalizeBackground(bg({ kind: "image" })).kind).toBe("default");
    expect(normalizeBackground(bg({ kind: "image", imageUrl: "data:image/png;base64,AA" })).kind).toBe("image");
    expect(normalizeBackground({ kind: "qualquer" as never }).kind).toBe("default");
    expect(normalizeBackground(null)).toEqual(DEFAULT_CHAT_BACKGROUND);
  });
});

describe("presets e desenho", () => {
  it("cada tema tem ~12 presets válidos, o padrão primeiro, sem ids repetidos", () => {
    for (const list of Object.values(BACKGROUND_PRESETS)) {
      expect(list.length).toBeGreaterThanOrEqual(10);
      expect(list[0]!.background.kind).toBe("default");
      expect(new Set(list.map((p) => p.id)).size).toBe(list.length);
      for (const p of list) expect(normalizeBackground(p.background)).toEqual(p.background);
    }
  });

  it("camada de cor", () => {
    expect(backgroundFill(DEFAULT_CHAT_BACKGROUND)).toBeNull();
    expect(backgroundFill(bg({ kind: "solid", color: "#101010" }))).toBe("#101010");
    expect(backgroundFill(bg({ kind: "gradient", color: "#101010", color2: "#202020", angle: 45 }))).toBe("linear-gradient(45deg, #101010, #202020)");
  });

  it("mesma aparência ignora véu, desfoque e desenhos", () => {
    const a = bg({ kind: "solid", color: "#101010" });
    expect(sameLook(a, { ...a, dim: 40, doodles: false })).toBe(true);
    expect(sameLook(a, { ...a, color: "#101011" })).toBe(false);
    expect(backgroundKey(a)).toBe(backgroundKey({ ...a, dim: 40 }));
    expect(backgroundKey(a)).not.toBe(backgroundKey(DEFAULT_CHAT_BACKGROUND));
  });
});
