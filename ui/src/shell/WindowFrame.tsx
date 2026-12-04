/**
 * Moldura da janela sem bordas do Windows: barra de título + conteúdo, com o fundo da casca
 * (`bg-chrome`, translúcido quando há Mica/Acrylic). Também acompanha o estado maximizado.
 *
 * Redimensionar pelas bordas fica com o Windows: o `tao` mantém `WS_THICKFRAME` na janela sem
 * moldura, então não desenhamos alças próprias.
 */
import { useEffect, type ReactNode } from "react";
import { useTheme } from "@/stores/theme";
import { TitleBar } from "./TitleBar";
import { windowApi } from "./window";

export function WindowFrame({ children }: { children: ReactNode }) {
  useEffect(() => {
    let alive = true;
    const sync = () => void windowApi.isMaximized().then((v) => alive && useTheme.getState().setMaximized(v));
    sync();
    const off = windowApi.onResized(sync);
    return () => {
      alive = false;
      void off.then((un) => un());
    };
  }, []);

  return (
    <div className="flex h-full flex-col overflow-hidden bg-chrome text-fg">
      <TitleBar />
      <div className="flex min-h-0 flex-1">{children}</div>
    </div>
  );
}
