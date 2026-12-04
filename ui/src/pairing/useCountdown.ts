import { useEffect, useState } from "react";

/** Segundos que faltam até `deadline` (ms), atualizado 4x/s; `null` sem prazo. */
export function useCountdown(deadline: number | null): number | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (deadline == null) return;
    setNow(Date.now());
    const t = setInterval(() => setNow(Date.now()), 250);
    return () => clearInterval(t);
  }, [deadline]);
  return deadline == null ? null : Math.max(0, (deadline - now) / 1000);
}
