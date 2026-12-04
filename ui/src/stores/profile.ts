/**
 * Perfil da conta (nome, recado, foto) e o "há status novo" do trilho.
 *
 *   const p = useProfile((s) => s.profile);           // Profile | null
 *   useProfile.getState().load();                     // ao conectar e quando a conta muda
 *   const unseen = useProfile((s) => s.statusUnseen); // ponto verde em Status
 */
import { create } from "zustand";
import { api } from "@/lib/ipc";
import type { Profile } from "@/lib/types";

interface ProfileStore {
  profile: Profile | null;
  statusUnseen: boolean;
  load: () => Promise<void>;
  setProfile: (p: Profile | null) => void;
  refreshStatuses: () => Promise<void>;
}

let statusTimer: ReturnType<typeof setTimeout> | null = null;

export const useProfile = create<ProfileStore>((set, get) => ({
  profile: null,
  statusUnseen: false,
  load: async () => {
    try {
      set({ profile: await api.getProfile() });
    } catch {
      /* sem perfil (ainda não conectado): o trilho mostra o boneco */
    }
  },
  setProfile: (profile) => set({ profile }),
  refreshStatuses: () => {
    // Agrupa rajadas de `statusChanged` (o histórico chega em lotes).
    if (statusTimer) clearTimeout(statusTimer);
    return new Promise<void>((resolve) => {
      statusTimer = setTimeout(async () => {
        statusTimer = null;
        try {
          const feed = await api.listStatuses();
          // "Recente" só tem status ainda não vistos (os vistos vão para `viewed`).
          const unseen = feed.recent.length > 0;
          if (unseen !== get().statusUnseen) set({ statusUnseen: unseen });
        } catch {
          /* backend sem status: sem ponto */
        }
        resolve();
      }, 150);
    });
  },
}));
