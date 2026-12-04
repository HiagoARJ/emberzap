import type { ActivityEntry } from "@/stores/chats";
import type { Chat, Contact, Jid } from "@/lib/types";

/** "digitando…", "gravando áudio…" ou, em grupo, "Ana está digitando…". */
export function activityText(entry: ActivityEntry, chat: Chat, contacts: ReadonlyMap<Jid, Contact>): string {
  const verb = entry.activity === "recording" ? "gravando áudio…" : "digitando…";
  if (chat.kind !== "group") return verb;
  const c = contacts.get(entry.participant);
  // Nome salvo na agenda primeiro (como no WhatsApp); o do perfil só para quem não está salvo.
  const full = c?.name?.trim() || c?.displayName?.trim() || c?.pushName?.trim();
  const name = full && !full.startsWith("+") ? full.split(/\s+/)[0] : full;
  return name ? `${name} está ${verb}` : verb;
}
