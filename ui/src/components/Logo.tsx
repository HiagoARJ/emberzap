/**
 * Marca do EmberZap dentro do app e o ícone do programa escolhido (Configurações ›
 * Personalização).
 *
 * API estável: <Logo size={20} className? />          // o ícone escolhido (o Padrão é o Emblema Z)
 *              <AppIconImage id="ocean" size={48} />    // uma variante específica (grade de escolha)
 *              appIconPreview(id, size)                 // URL da prévia de uma variante embutida
 *
 * Ícone próprio que não carrega (arquivo apagado) cai na marca padrão.
 */
import { useState } from "react";
import { APP_ICON_PREVIEWS, APP_LOGO_SMALL_URL } from "@/icons";
import type { AppIconId } from "@/lib/types";
import { useFileUrl, useSettings } from "@/stores/settings";

export function appIconPreview(id: Exclude<AppIconId, "custom">, size = 64): string {
  // O emblema tem uma cópia de 64 px: reduzida pelo navegador a 16–32 px fica mais nítida.
  if (id === "default" && size <= 32) return APP_LOGO_SMALL_URL;
  return APP_ICON_PREVIEWS[id] ?? APP_ICON_PREVIEWS.default;
}

export function AppIconImage({ id, url, size = 48, className }: { id: AppIconId; url?: string | null; size?: number; className?: string }) {
  const [broken, setBroken] = useState<string | null>(null);
  const fallback = appIconPreview("default", size);
  const wanted = id === "custom" ? (url ?? fallback) : appIconPreview(id, size);
  const src = broken === wanted ? fallback : wanted;
  return (
    <img
      src={src}
      width={size}
      height={size}
      alt=""
      aria-hidden
      draggable={false}
      className={className}
      style={id === "custom" && src !== fallback ? { objectFit: "cover", borderRadius: size * 0.22 } : undefined}
      onError={() => setBroken(wanted)}
    />
  );
}

/** Marca dentro do app (barra de título, abertura, pareamento): o ícone escolhido em
 *  Personalização, o mesmo da barra de tarefas, da bandeja e do Explorer. */
export function Logo({ size = 20, className }: { size?: number; className?: string }) {
  const id = useSettings((s) => s.settings.appIcon);
  const customUrl = useFileUrl(useSettings((s) => s.settings.customIconPath));
  return <AppIconImage id={id} url={customUrl} size={size} className={className} />;
}
