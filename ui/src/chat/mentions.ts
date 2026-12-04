// Menções no compositor: o "@" sendo digitado, a busca nos participantes do grupo e a troca de
// "@Nome" (o que o usuário vê no campo) por "@<número>" (o que o WhatsApp espera) no envio. O
// backend tira o `mentionedJid` desses "@<número>".
import type { Jid, Participant } from "@/lib/types";

/** "@" sendo digitado: posição dele e o que veio depois, até o cursor. */
export interface MentionQuery {
  start: number;
  query: string;
}

/** Quanto do nome dá para digitar depois do "@" antes de a lista desistir. */
const MAX_QUERY = 40;

/** O "@" antes do cursor que abre a lista: no começo ou depois de espaço, sem quebra de linha
 *  no meio e sem começar com espaço. */
export function mentionQueryAt(text: string, caret: number): MentionQuery | null {
  const from = Math.max(0, caret - MAX_QUERY - 1);
  const at = text.lastIndexOf("@", caret - 1);
  if (at < from || at < 0) return null;
  if (at > 0 && !/\s/.test(text[at - 1]!)) return null;
  const query = text.slice(at + 1, caret);
  if (/[\n\r]/.test(query) || query.startsWith(" ") || query.includes("@")) return null;
  return { start: at, query };
}

/** Sem acento e em minúsculas, para "joao" achar "João". */
export function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

/** Participantes que casam com o que foi digitado: pelo começo de qualquer palavra do nome
 *  salvo ou do nome de perfil, pelo nome inteiro, ou pelos dígitos do número. */
export function matchParticipants(list: readonly Participant[], query: string): Participant[] {
  const q = fold(query).trim();
  if (!q) return [...list];
  const digits = query.replace(/\D/g, "");
  return list.filter((p) => {
    const names = [p.name, p.pushName ?? ""].map(fold).filter(Boolean);
    const byName = names.some((n) => n.startsWith(q) || n.split(/\s+/).some((w) => w.startsWith(q)) || (q.includes(" ") && n.includes(q)));
    const byNumber = digits.length >= 3 && p.jid.split("@")[0]!.includes(digits);
    return byName || byNumber;
  });
}

/** "@Nome" das menções escolhidas viram "@<usuário do JID>"; nomes mais longos primeiro, para
 *  "@Ana Paula" não virar "@<Ana>Paula". */
export function applyMentions(text: string, chosen: ReadonlyMap<string, Jid>): string {
  let out = text;
  for (const [name, jid] of [...chosen].sort((a, b) => b[0].length - a[0].length)) {
    out = out.split(`@${name}`).join(`@${jid.split("@")[0]}`);
  }
  return out;
}
