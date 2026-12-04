import { describe, expect, it } from "vitest";
import {
  AVATAR_COLORS,
  avatarColor,
  formatBytes,
  formatChatTime,
  formatClock,
  formatCountdown,
  formatDayLabel,
  formatDuration,
  formatPairingCode,
  formatPhoneInput,
  formatUnread,
  initials,
  matchesQuery,
  normalizeText,
  phoneFromJid,
} from "./format";

const at = (y: number, mo: number, d: number, h = 12, mi = 0) => Math.floor(new Date(y, mo - 1, d, h, mi).getTime() / 1000);
// Quarta-feira, 18/11/2026, 15:30 (hora local).
const NOW = new Date(2026, 10, 18, 15, 30);

describe("datas pt-BR", () => {
  it("hoje mostra a hora", () => {
    expect(formatChatTime(at(2026, 11, 18, 9, 5), NOW)).toBe("09:05");
    expect(formatChatTime(at(2026, 11, 18, 0, 0), NOW)).toBe("00:00");
    expect(formatClock(at(2026, 11, 18, 23, 59))).toBe("23:59");
  });

  it("ontem, mesmo que tenha sido há poucas horas", () => {
    expect(formatChatTime(at(2026, 11, 17, 23, 50), NOW)).toBe("Ontem");
    expect(formatChatTime(at(2026, 11, 17, 0, 1), NOW)).toBe("Ontem");
  });

  it("até 6 dias atrás mostra o dia da semana", () => {
    expect(formatChatTime(at(2026, 11, 16), NOW)).toBe("Segunda-feira");
    expect(formatChatTime(at(2026, 11, 15), NOW)).toBe("Domingo");
    expect(formatChatTime(at(2026, 11, 12), NOW)).toBe("Quinta-feira");
  });

  it("depois disso, dd/mm/aaaa", () => {
    expect(formatChatTime(at(2026, 11, 11), NOW)).toBe("11/11/2026");
    expect(formatChatTime(at(2025, 1, 3), NOW)).toBe("03/01/2025");
  });

  it("sem mensagem não mostra nada", () => {
    expect(formatChatTime(0, NOW)).toBe("");
  });

  it("separador de dia da conversa", () => {
    expect(formatDayLabel(at(2026, 11, 18), NOW)).toBe("Hoje");
    expect(formatDayLabel(at(2026, 11, 17), NOW)).toBe("Ontem");
    expect(formatDayLabel(at(2026, 11, 14), NOW)).toBe("Sábado");
    expect(formatDayLabel(at(2026, 3, 1), NOW)).toBe("1 de março de 2026");
  });
});

describe("busca", () => {
  it("ignora acentos, maiúsculas e espaços extras", () => {
    expect(normalizeText("  Álvaro   CONCEIÇÃO ")).toBe("alvaro conceicao");
    expect(matchesQuery("João Victor", "x@s.whatsapp.net", "joao")).toBe(true);
    expect(matchesQuery("Família Araújo", "x@g.us", "FAMILIA ara")).toBe(true);
    expect(matchesQuery("Ana", "x@s.whatsapp.net", "bia")).toBe(false);
  });

  it("acha pelo número, com ou sem formatação", () => {
    const jid = "5511987654321@s.whatsapp.net";
    expect(matchesQuery("Mãe", jid, "98765")).toBe(true);
    expect(matchesQuery("Mãe", jid, "(11) 98765-4321")).toBe(true);
    expect(matchesQuery("Mãe", jid, "+55 11 9876")).toBe(true);
    expect(matchesQuery("Mãe", jid, "12345")).toBe(false);
  });

  it("texto com poucos dígitos não casa com qualquer número", () => {
    expect(matchesQuery("Mãe", "5511987654321@s.whatsapp.net", "a1")).toBe(false);
    expect(matchesQuery("Mãe", "5511987654321@s.whatsapp.net", "98")).toBe(false);
  });

  it("busca vazia casa com tudo", () => {
    expect(matchesQuery("Qualquer", "x", "   ")).toBe(true);
  });
});

describe("avatar", () => {
  it("cor estável por JID e sempre da paleta", () => {
    const jid = "5511987654321@s.whatsapp.net";
    expect(avatarColor(jid)).toBe(avatarColor(jid));
    expect(AVATAR_COLORS).toContain(avatarColor(jid));
    const colors = new Set(Array.from({ length: 60 }, (_, i) => avatarColor(`55119${i}@s.whatsapp.net`)));
    expect(colors.size).toBeGreaterThan(5);
  });

  it("iniciais", () => {
    expect(initials("Ana Beatriz Souza")).toBe("AS");
    expect(initials("pedro")).toBe("P");
    expect(initials("Mãe ❤️")).toBe("M");
    expect(initials("Dr. Ricardo (Dentista)")).toBe("DD");
    expect(initials("+55 21 91234-5678")).toBe("");
    expect(initials("Élise Ômega")).toBe("ÉÔ");
  });
});

describe("telefone e pareamento", () => {
  it("número legível a partir do JID", () => {
    expect(phoneFromJid("5511987654321@s.whatsapp.net")).toBe("+55 11 98765-4321");
    expect(phoneFromJid("551133334444@s.whatsapp.net")).toBe("+55 11 3333-4444");
    expect(phoneFromJid("5511987654321:12@s.whatsapp.net")).toBe("+55 11 98765-4321");
    expect(phoneFromJid("120363041122334455@g.us")).toBeNull();
  });

  it("máscara do campo", () => {
    expect(formatPhoneInput("")).toBe("");
    expect(formatPhoneInput("55")).toBe("+55");
    expect(formatPhoneInput("5511")).toBe("+55 11");
    expect(formatPhoneInput("551198765")).toBe("+55 11 9876-5");
    expect(formatPhoneInput("5511987654321")).toBe("+55 11 98765-4321");
    expect(formatPhoneInput("+55 (11) 98765-4321")).toBe("+55 11 98765-4321");
    expect(formatPhoneInput("14155550123")).toBe("+14155550123");
  });

  it("código de pareamento com traço", () => {
    expect(formatPairingCode("abcd1234")).toBe("ABCD-1234");
    expect(formatPairingCode("ABCD-1234")).toBe("ABCD-1234");
  });

  it("contagem regressiva", () => {
    expect(formatCountdown(42)).toBe("0:42");
    expect(formatCountdown(60)).toBe("1:00");
    expect(formatCountdown(0.2)).toBe("0:01");
    expect(formatCountdown(-3)).toBe("0:00");
  });
});

describe("números", () => {
  it("selo de não lidas", () => {
    expect(formatUnread(7)).toBe("7");
    expect(formatUnread(1000)).toBe("999+");
  });

  it("bytes e duração", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(1_258_291)).toBe("1,2 MB");
    expect(formatDuration(65)).toBe("1:05");
    expect(formatDuration(3723)).toBe("1:02:03");
  });
});

describe("prévia e nova conversa", () => {
  it("tira o emoji de mídia do começo, também depois do remetente", async () => {
    const { stripPreviewEmoji } = await import("./format");
    expect(stripPreviewEmoji("📷 Foto")).toBe("Foto");
    expect(stripPreviewEmoji("Ana: 🎤 Mensagem de voz")).toBe("Ana: Mensagem de voz");
    expect(stripPreviewEmoji("Bom dia ☀️")).toBe("Bom dia ☀️");
  });

  it("número digitado vira JID; texto não", async () => {
    const { jidFromTypedNumber } = await import("./format");
    expect(jidFromTypedNumber("+55 (11) 91234-5678")).toBe("5511912345678@s.whatsapp.net");
    expect(jidFromTypedNumber("ana 11912345678")).toBeNull();
    expect(jidFromTypedNumber("1234")).toBeNull();
  });

  it("queryMatcher casa nome normalizado e número", async () => {
    const { queryMatcher, normalizeText } = await import("./format");
    expect(queryMatcher("  ")).toBeNull();
    const m = queryMatcher("JOÃO")!;
    expect(m(normalizeText("João Victor"), "x@s.whatsapp.net")).toBe(true);
    expect(queryMatcher("9123")!(normalizeText("Fulano"), "5511991234567@s.whatsapp.net")).toBe(true);
  });

  it("duração da prévia", async () => {
    const { formatPreviewDuration } = await import("./format");
    expect(formatPreviewDuration(10)).toBe("0:10");
    expect(formatPreviewDuration(null)).toBeNull();
  });
});
