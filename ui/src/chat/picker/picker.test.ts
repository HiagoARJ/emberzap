import { Virtualizer } from "@tanstack/react-virtual";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { BackendEvent, PickerMediaItem, StickerPack } from "@/lib/types";
import * as DATA from "./emoji-data";
import { applyTone, buildEmojiData, emojiName, flagOf, removeTones, searchEmoji, toneOf, type EmojiData } from "./emoji";
import { RECENT_KEY, RECENT_MAX, readRecent, readTab, readTones, rememberEmoji, rememberTone, writeTab } from "./prefs";
import { chunk, columnsFor, mosaicHeight, sectionAt, sectionRows } from "./rows";
import { createMockPicker } from "./mock-picker";
import { installPickerBackend } from "./backend";
import { allStickers, applyDownloaded, loadList, markUsed, reconcile, resetPickerStore, setFavorite, sourceKey } from "./store";
import { filterStickers } from "./StickerPane";
import { filterGifs } from "./GifPane";

const RGI = new RegExp("^\\p{RGI_Emoji}$", "v");
let data: EmojiData;

beforeAll(() => {
  data = buildEmojiData(DATA);
});

describe("dados e índice de emoji", () => {
  it("tem as 9 seções na ordem e mais de 1500 emojis válidos", () => {
    expect(data.groups.map((g) => g.id)).toEqual(["smileys", "people", "animals", "food", "activities", "travel", "objects", "symbols", "flags"]);
    expect(data.all.length).toBeGreaterThan(1500);
    for (const it of data.all) {
      expect(RGI.test(it.e), `${it.e} (${it.name})`).toBe(true);
      expect(it.name.length).toBeGreaterThan(1);
    }
  });

  it("todo emoji marcado com tom vira um emoji válido em cada tom", () => {
    const toned = data.all.filter((it) => it.tone);
    expect(toned.length).toBeGreaterThan(200);
    for (const it of toned) for (const t of [1, 3, 5] as const) expect(RGI.test(applyTone(it.e, t)), `${it.e} tom ${t}`).toBe(true);
  });

  it("não repete emoji", () => {
    const seen = new Set<string>();
    const dup = data.all.filter((it) => (seen.has(it.e) ? true : (seen.add(it.e), false))).map((it) => it.e);
    expect(dup).toEqual([]);
  });

  it("bandeiras com nome em pt-BR", () => {
    expect(flagOf("br")).toBe("🇧🇷");
    const flags = data.groups.at(-1)!;
    expect(flags.items.length).toBeGreaterThan(250);
    expect(flags.items.find((f) => f.e === "🇧🇷")?.name).toBe("bandeira: Brasil");
    expect(flags.items[0]!.e).toBe("🏁");
  });

  it("busca sem acento, por prefixo, com todos os termos, nome antes de extras", () => {
    expect(searchEmoji(data, "coracao").map((e) => e.e)).toContain("❤️");
    expect(searchEmoji(data, "CORAÇÃO VERM").map((e) => e.e)).toEqual(["❤️"]);
    expect(searchEmoji(data, "joinha")[0]!.e).toBe("👍");
    expect(searchEmoji(data, "bandeira brasil").map((e) => e.e)).toEqual(["🇧🇷"]);
    expect(searchEmoji(data, "gato").slice(0, 3).every((e) => e.nameKey.includes(" gato"))).toBe(true);
    expect(searchEmoji(data, "   ")).toEqual([]);
    expect(searchEmoji(data, "xyzxyz")).toEqual([]);
  });

  it("um emoji digitado (com tom) encontra a si mesmo", () => {
    expect(searchEmoji(data, "👍🏽")[0]!.e).toBe("👍");
    expect(emojiName(data, "👍🏿")).toBe("polegar para cima");
  });

  it("busca é rápida (índice montado uma vez)", () => {
    const t0 = performance.now();
    for (const q of ["c", "co", "cor", "cora", "coraç", "coraçã", "coração", "sorriso", "band", "a"]) searchEmoji(data, q);
    expect(performance.now() - t0).toBeLessThan(60);
  });
});

describe("tons de pele", () => {
  it("põe o modificador depois do 1º caractere e tira o FE0F", () => {
    expect(applyTone("✌️", 3)).toBe("✌🏽");
    expect(applyTone("👍", 1)).toBe("👍🏻");
    expect(applyTone("🧑‍⚕️", 3)).toBe("🧑🏽‍⚕️");
    expect(applyTone("🕵️‍♀️", 5)).toBe("🕵🏿‍♀️");
    expect(applyTone("👍🏿", 0)).toBe("👍");
    expect(applyTone("👍🏿", 2)).toBe("👍🏼");
    expect(toneOf("👍🏾")).toBe(4);
    expect(toneOf("👍")).toBe(0);
    expect(removeTones("🧑🏽‍⚕️")).toBe("🧑‍⚕️");
  });
});

describe("preferências (recentes, tons, aba)", () => {
  let mem: Map<string, string>;
  beforeEach(() => {
    mem = new Map();
    vi.stubGlobal("localStorage", {
      getItem: (k: string) => mem.get(k) ?? null,
      setItem: (k: string, v: string) => void mem.set(k, v),
    });
  });
  afterEach(() => vi.unstubAllGlobals());

  it("recentes: mais novo primeiro, sem repetir (nem com outro tom), com limite", () => {
    rememberEmoji("😀");
    rememberEmoji("👍");
    rememberEmoji("😀");
    expect(readRecent()).toEqual(["😀", "👍"]);
    rememberEmoji("👍🏽");
    expect(readRecent()).toEqual(["👍🏽", "😀"]);
    for (let i = 0; i < 60; i++) rememberEmoji(String.fromCodePoint(0x1f400 + i));
    expect(readRecent()).toHaveLength(RECENT_MAX);
  });

  it("aguenta JSON inválido e armazenamento que falha", () => {
    mem.set(RECENT_KEY, "{oops");
    expect(readRecent()).toEqual([]);
    vi.stubGlobal("localStorage", {
      getItem: () => {
        throw new Error("bloqueado");
      },
      setItem: () => {
        throw new Error("bloqueado");
      },
    });
    expect(() => rememberEmoji("😀")).not.toThrow();
    expect(readRecent()).toEqual([]);
    expect(readTab()).toBe("emoji");
    expect(() => writeTab("gif")).not.toThrow();
  });

  it("tom por emoji e última aba", () => {
    rememberTone("👍🏾");
    expect(readTones()).toEqual({ "👍": 4 });
    rememberTone("👍");
    expect(readTones()).toEqual({});
    writeTab("sticker");
    expect(readTab()).toBe("sticker");
  });
});

describe("linhas da grade", () => {
  it("seções viram cabeçalho + fileiras; vazias são puladas", () => {
    const { rows, sectionStart } = sectionRows(
      [
        { id: "a", label: "A", items: [] },
        { id: "b", label: "B", items: [1, 2, 3, 4, 5] },
        { id: "c", label: "C", items: [6, 7] },
      ],
      2,
    );
    expect(rows.map((r) => (r.kind === "header" ? r.label : r.items.join(",")))).toEqual(["B", "1,2", "3,4", "5", "C", "6,7"]);
    expect(sectionStart).toEqual([-1, 0, 4]);
    expect(sectionAt(rows, 3)).toBe(1);
    expect(sectionAt(rows, 99)).toBe(2);
  });

  it("colunas, fatias e altura do mosaico", () => {
    expect(columnsFor(536, 44, 6)).toBe(12);
    expect(columnsFor(100, 44, 6)).toBe(6);
    expect(chunk([1, 2, 3, 4, 5], 5)).toEqual([[1, 2, 3, 4, 5]]);
    expect(mosaicHeight(170, 480, 270)).toBe(96);
    expect(mosaicHeight(170, 100, 1000)).toBe(272);
    expect(mosaicHeight(170, null, null)).toBe(128);
  });

  it("virtualizador por linhas: só as linhas visíveis (+ margem) entram no DOM", () => {
    const { rows } = sectionRows(
      data.groups.map((g) => ({ id: g.id, label: g.label, items: g.items })),
      12,
    );
    let offset = 0;
    let onOffset: ((o: number, scrolling: boolean) => void) | null = null;
    const el = {} as Element;
    const v = new Virtualizer<Element, Element>({
      count: rows.length,
      getScrollElement: () => el,
      estimateSize: (i) => (rows[i]!.kind === "header" ? 34 : 44),
      overscan: 3,
      observeElementRect: (_i, cb) => {
        cb({ width: 536, height: 412 });
        return () => undefined;
      },
      observeElementOffset: (_i, cb) => {
        onOffset = cb;
        cb(offset, false);
        return () => undefined;
      },
      scrollToFn: (o) => {
        offset = o;
        onOffset?.(o, false);
      },
      onChange: () => undefined,
      initialRect: { width: 536, height: 412 },
    });
    const cleanup = v._didMount();
    v._willUpdate();
    const first = v.getVirtualItems();
    expect(rows.length).toBeGreaterThan(130);
    expect(first.length).toBeLessThanOrEqual(Math.ceil(412 / 34) + 3);
    expect(first[0]!.index).toBe(0);
    onOffset!(5000, true);
    const mid = v.getVirtualItems();
    expect(mid.length).toBeLessThanOrEqual(Math.ceil(412 / 34) + 6);
    expect(mid[0]!.start).toBeLessThanOrEqual(5000);
    expect(mid.at(-1)!.end).toBeGreaterThanOrEqual(5000 + 412);
    cleanup();
  });
});

describe("simulador do painel", () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it("lista recentes, pacotes e GIFs; figurinhas pendentes baixam depois", async () => {
    const events: BackendEvent[] = [];
    const cmd = createMockPicker((e) => events.push(e), { instant: true, downloadMs: 10 });
    const recent = (await cmd.list_picker_media!({ source: "recentStickers", search: null })) as PickerMediaItem[];
    expect(recent.length).toBe(23);
    expect(recent.every((it) => it.kind === "sticker" && it.media.mime === "image/webp")).toBe(true);
    const pending = recent.filter((it) => !it.media.localUrl);
    expect(pending.length).toBeGreaterThan(0);
    expect(pending.every((it) => it.media.thumbnail?.startsWith("data:image/svg+xml"))).toBe(true);
    await vi.advanceTimersByTimeAsync(2000);
    const dl = events.filter((e) => e.type === "mediaDownloaded");
    expect(dl.map((e) => e.type === "mediaDownloaded" && e.key.id).sort()).toEqual(pending.map((it) => it.id).sort());
    const again = (await cmd.list_picker_media!({ source: "recentStickers", search: null })) as PickerMediaItem[];
    expect(again.every((it) => it.media.localUrl)).toBe(true);

    const packs = (await cmd.list_sticker_packs!({})) as StickerPack[];
    expect(packs.length).toBe(3);
    const inPack = (await cmd.list_picker_media!({ source: { pack: packs[1]!.id }, search: null })) as PickerMediaItem[];
    expect(inPack.length).toBe(packs[1]!.itemCount);
    const gifs = (await cmd.list_picker_media!({ source: "recentGifs", search: null })) as PickerMediaItem[];
    expect(gifs.length).toBeGreaterThan(20);
    expect(gifs.every((g) => g.kind === "gif" && g.media.width && g.media.height)).toBe(true);
  });

  it("favoritar, enviar e criar", async () => {
    const cmd = createMockPicker(() => undefined, { instant: true, count: 5 });
    const favs = async () => ((await cmd.list_picker_media!({ source: "favoriteStickers", search: null })) as PickerMediaItem[]).map((it) => it.id);
    expect(await favs()).not.toContain("st-r1");
    await cmd.set_sticker_favorite!({ id: "st-r1", favorite: true });
    expect(await favs()).toContain("st-r1");
    await cmd.set_sticker_favorite!({ id: "st-r1", favorite: false });
    expect(await favs()).not.toContain("st-r1");

    await cmd.send_picker_media!({ chat: "x@s.whatsapp.net", id: "st-r3", quoted: null });
    const recent = (await cmd.list_picker_media!({ source: "recentStickers", search: null })) as PickerMediaItem[];
    expect(recent[0]!.id).toBe("st-r3");
    expect(recent[0]!.lastUsed).not.toBeNull();
    await expect(cmd.send_picker_media!({ chat: "x", id: "nada", quoted: null })).rejects.toThrow();
    expect(await cmd.create_sticker!({ sourcePath: "C:\\tmp\\foto.png" })).toBe("C:\\tmp\\foto-figurinha.webp");
    const big = createMockPicker(() => undefined, { instant: true, count: 2000 });
    expect(((await big.list_picker_media!({ source: "recentStickers", search: null })) as unknown[]).length).toBe(2000);
  });
});

describe("cache das listas e buscas locais", () => {
  beforeEach(() => {
    resetPickerStore();
    const cmd = createMockPicker(() => undefined, { instant: true, downloadMs: 1e9 });
    installPickerBackend({
      onBackendEvent: async () => () => undefined,
      api: {
        listPickerMedia: (source, search) => cmd.list_picker_media!({ source, search }) as Promise<PickerMediaItem[]>,
        listStickerPacks: () => cmd.list_sticker_packs!({}) as Promise<StickerPack[]>,
        sendPickerMedia: (chat, id, quoted) => cmd.send_picker_media!({ chat, id, quoted }) as Promise<void>,
        setStickerFavorite: (id, favorite) => cmd.set_sticker_favorite!({ id, favorite }) as Promise<void>,
        createSticker: (sourcePath) => cmd.create_sticker!({ sourcePath }) as Promise<string>,
        createVideoSticker: (sourcePath) => cmd.create_video_sticker!({ sourcePath }) as Promise<string>,
        sendMedia: async () => undefined,
        saveTemp: async (name) => `C:\\tmp\\${name}`,
        prepareStickerSound: async (sourcePath) => ({ path: sourcePath, durationSecs: 1, waveform: [] }),
        sendSoundSticker: async () => undefined,
        pickerStickerAudio: async (id) => id,
        voiceStart: async () => undefined,
        voiceStopKeep: async () => null,
        audioPlay: async () => undefined,
        audioStop: async () => undefined,
      },
    });
  });

  const settle = () => new Promise((r) => setTimeout(r, 0));

  it("favoritar atualiza todas as listas; download troca a mídia; enviar sobe nos recentes", async () => {
    loadList("recentStickers");
    loadList("favoriteStickers");
    await settle();
    const all = allStickers();
    expect(all.length).toBeGreaterThan(20);
    const item = all.find((it) => !it.favorite)!;
    await setFavorite(item, true);
    expect(allStickers().find((it) => it.id === item.id)!.favorite).toBe(true);
    const pending = all.find((it) => !it.media.localUrl)!;
    applyDownloaded(pending.id, "C:\\x.webp", "data:image/webp;base64,AA");
    expect(allStickers().find((it) => it.id === pending.id)!.media.localUrl).toBe("data:image/webp;base64,AA");
    const last = all.at(-1)!;
    markUsed(last);
    expect(allStickers()[0]!.id).toBe(last.id);
    expect(sourceKey({ pack: "p1" })).toBe("pack:p1");
  });

  it("revalidar sem mudança reaproveita a lista e os objetos", async () => {
    const cmd = createMockPicker(() => undefined, { instant: true, downloadMs: 1e9 });
    const a = (await cmd.list_picker_media!({ source: "recentStickers", search: null })) as PickerMediaItem[];
    const b = (await cmd.list_picker_media!({ source: "recentStickers", search: null })) as PickerMediaItem[];
    expect(b).not.toBe(a);
    expect(reconcile(a, b)).toBe(a);
    const changed = b.map((it, i) => (i === 2 ? { ...it, favorite: !it.favorite } : it));
    const r = reconcile(a, changed);
    expect(r).not.toBe(a);
    expect(r[0]).toBe(a[0]);
    expect(r[2]).toBe(changed[2]);
    expect(reconcile(null, b)).toBe(b);
  });

  it("busca de figurinhas e GIFs pelo nome do emoji em pt-BR", async () => {
    const emoji = await import("./emoji");
    await emoji.loadEmojiData();
    loadList("recentStickers");
    loadList("recentGifs");
    await settle();
    const stickers = allStickers();
    const hits = filterStickers(stickers, "chorando");
    expect(hits.length).toBeGreaterThan(0);
    expect(hits.every((it) => it.emojis.some((e) => ["😂", "😢", "😭", "🤣", "😹", "😿"].includes(e)))).toBe(true);
    expect(filterStickers(stickers, "🙏").every((it) => it.emojis.includes("🙏"))).toBe(true);
    expect(filterStickers(stickers, "")).toHaveLength(stickers.length);
    const gifs = (await createMockPicker(() => undefined, { instant: true }).list_picker_media!({ source: "recentGifs", search: null })) as PickerMediaItem[];
    expect(filterGifs(gifs, "festa").length).toBeGreaterThan(0);
  });
});
