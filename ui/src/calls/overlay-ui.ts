// Menu de dispositivo aberto na janela da ligação. Fica numa store (e não em `useState`) para o
// laboratório poder abrir pela URL (`?devices=input|output`) sem simular clique.
import { create } from "zustand";

export type DeviceMenu = "input" | "output" | null;

export const useCallOverlayUi = create<{ deviceMenu: DeviceMenu; setDeviceMenu: (m: DeviceMenu) => void }>((set) => ({
  deviceMenu: null,
  setDeviceMenu: (deviceMenu) => set({ deviceMenu }),
}));
