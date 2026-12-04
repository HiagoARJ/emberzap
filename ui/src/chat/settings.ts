// `enterToSend` vem da store de configurações da casca; o compositor só lê.
import { useSettings } from "@/stores/settings";

export const useEnterToSend = (): boolean => useSettings((s) => s.settings.enterToSend);
