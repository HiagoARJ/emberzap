/**
 * Estado da seção de ligações, compartilhado entre o painel da esquerda (`CallsPanel`) e a área da
 * direita (`CallsHome`, que mostra os detalhes da linha escolhida).
 *
 *   useCallsStore((s) => s.groups)           // linhas de "Recentes" (já agrupadas)
 *   useCallsStore.getState().select(id)      // abre os detalhes à direita (`null` fecha)
 *   placeCall(jid)                           // liga; erro do backend vira toast
 *   toggleFavorite(jid) / isFavorite(jid)    // Favoritos (gravados nas configurações)
 */
import { toast } from "sonner";
import { create } from "zustand";
import { errorMessage } from "@/lib/ipc";
import { phoneFromJid } from "@/lib/format";
import type { CallLogEntry, Contact, Jid } from "@/lib/types";
import { useSettings } from "@/stores/settings";
import { backend } from "./backend";
import { groupCalls, type CallGroup } from "./logic";

interface CallsStore {
  calls: CallLogEntry[];
  groups: CallGroup[];
  loaded: boolean;
  contacts: Contact[];
  contactsLoaded: boolean;
  /** Linha cujos detalhes estão abertos à direita (id do `CallGroup`). */
  selected: string | null;
  /** Ligação sendo pedida agora (desabilita o botão de ligar repetido). */
  placing: Jid | null;
  /** Abrir a conversa (registrado pelo `CallsPanel`, que recebe isso da casca). */
  openChat: ((jid: Jid) => void) | null;
  load: () => Promise<void>;
  loadContacts: () => Promise<void>;
  select: (id: string | null) => void;
  setOpenChat: (fn: ((jid: Jid) => void) | null) => void;
}

let loading: Promise<void> | null = null;

export const useCallsStore = create<CallsStore>((set, get) => ({
  calls: [],
  groups: [],
  loaded: false,
  contacts: [],
  contactsLoaded: false,
  selected: null,
  placing: null,
  openChat: null,

  load: () => {
    loading ??= (async () => {
      try {
        const calls = await backend.api.listCalls();
        const groups = groupCalls(calls);
        const sel = get().selected;
        // A linha aberta pode ter mudado de id (chegou ligação nova do mesmo contato) ou sumido.
        const keep = sel && !groups.some((g) => g.id === sel) ? (groups.find((g) => g.items.some((i) => i.id === sel))?.id ?? null) : sel;
        set({ calls, groups, loaded: true, selected: keep });
      } catch (e) {
        set({ loaded: true });
        toast.error(errorMessage(e), { description: "Histórico de ligações" });
      } finally {
        loading = null;
      }
    })();
    return loading;
  },

  loadContacts: async () => {
    try {
      const contacts = await backend.api.listContacts();
      set({ contacts, contactsLoaded: true });
    } catch (e) {
      set({ contactsLoaded: true });
      toast.error(errorMessage(e), { description: "Contatos" });
    }
  },

  select: (selected) => set({ selected }),
  setOpenChat: (openChat) => set({ openChat }),
}));

/** Nome e foto de um JID: agenda › histórico de ligações › número. */
export function peerInfo(jid: Jid, contacts: readonly Contact[], calls: readonly CallLogEntry[]): { name: string; avatarUrl: string | null } {
  const c = contacts.find((x) => x.jid === jid);
  const fromLog = calls.find((x) => x.peer === jid);
  const name = c?.displayName || fromLog?.peerName || phoneFromJid(jid) || jid.split("@")[0] || jid;
  return { name, avatarUrl: c?.avatarUrl ?? fromLog?.avatarUrl ?? null };
}

export async function placeCall(jid: Jid): Promise<void> {
  const s = useCallsStore.getState();
  if (s.placing) return;
  useCallsStore.setState({ placing: jid });
  try {
    await backend.api.startCall(jid);
  } catch (e) {
    toast.error(errorMessage(e), { description: "Não foi possível ligar" });
  } finally {
    useCallsStore.setState({ placing: null });
  }
}

export async function clearHistory(): Promise<void> {
  try {
    await backend.api.clearCallLog();
    useCallsStore.setState({ selected: null });
    await useCallsStore.getState().load();
  } catch (e) {
    toast.error(errorMessage(e), { description: "Limpar histórico de ligações" });
  }
}

export function isFavorite(jid: Jid): boolean {
  return useSettings.getState().settings.favoriteCallContacts.includes(jid);
}

export function setFavorite(jid: Jid, on: boolean): Promise<void> {
  const list = useSettings.getState().settings.favoriteCallContacts;
  const has = list.includes(jid);
  if (has === on) return Promise.resolve();
  return useSettings.getState().update({ favoriteCallContacts: on ? [...list, jid] : list.filter((x) => x !== jid) });
}
