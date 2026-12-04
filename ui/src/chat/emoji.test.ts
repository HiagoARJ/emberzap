import { describe, expect, it } from "vitest";
import { EMOJI_CATEGORIES, searchEmoji } from "./emoji-data";
import { isEmojiOnly } from "./format";

describe("emoji", () => {
  it("toda entrada da lista é um emoji só", () => {
    for (const cat of EMOJI_CATEGORIES) {
      expect(cat.items.length).toBeGreaterThan(10);
      for (const item of cat.items) {
        expect(isEmojiOnly(item.emoji), `${cat.id}: ${item.emoji}`).toBe(true);
        expect(item.keywords.length).toBeGreaterThan(0);
      }
    }
  });

  it("busca sem acento e por prefixo", () => {
    expect(searchEmoji("coracao")).toContain("❤️");
    expect(searchEmoji("joi")).toContain("👍");
    expect(searchEmoji("bandeira bras")).toEqual(["🇧🇷"]);
    expect(searchEmoji("bandeira bra")).toEqual(["🇧🇷", "🏳️"]);
    expect(searchEmoji("   ")).toEqual([]);
    expect(searchEmoji("xyzxyz")).toEqual([]);
  });
});
