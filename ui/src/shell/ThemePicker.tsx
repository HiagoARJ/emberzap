/**
 * Botão de paleta na barra de título: escolhe o tema de cores ("Padrão" + `PALETTES`). A troca é
 * na hora (store de tema) e fica gravada nas configurações.
 */
import { useRef, useState } from "react";
import { Menu, type MenuEntry } from "@/components/Menu";
import { IconPalette } from "@/icons";
import { cn } from "@/lib/cn";
import { PALETTES, type Palette } from "@/stores/palettes";
import { useSettings } from "@/stores/settings";
import { useTheme } from "@/stores/theme";

/** Três bolinhas: fundo, bolha enviada e destaque. */
function Swatch({ colors }: { colors: [string, string, string] }) {
  return (
    <span aria-hidden className="flex shrink-0 -space-x-1.5">
      {colors.map((c, i) => (
        <span key={i} className="h-4 w-4 rounded-full border border-fg/20" style={{ background: c }} />
      ))}
    </span>
  );
}

function Option({ name, colors, note }: { name: string; colors: [string, string, string]; note?: string }) {
  return (
    <span className="flex min-w-0 items-center gap-2.5">
      <Swatch colors={colors} />
      <span className="truncate">{name}</span>
      {note && <span className="ml-auto pl-2 text-[11px] text-muted">{note}</span>}
    </span>
  );
}

const swatchOf = (p: Palette): [string, string, string] => [p.bg, p.bubbleOut, p.accent];

export function ThemePicker({ className }: { className?: string }) {
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const current = useTheme((s) => s.palette);

  const choose = (id: string | null) => {
    useTheme.getState().setPalette(id);
    void useSettings.getState().update({ palette: id });
  };

  const items: MenuEntry[] = [
    {
      label: <Option name="Padrão" colors={["#161717", "#144d37", "#21c063"]} note="claro/escuro" />,
      checked: current === null,
      onSelect: () => choose(null),
    },
    { section: "Escuros" },
    ...PALETTES.filter((p) => p.base === "dark").map((p) => ({ label: <Option name={p.name} colors={swatchOf(p)} />, checked: current === p.id, onSelect: () => choose(p.id) })),
    { section: "Claros" },
    ...PALETTES.filter((p) => p.base === "light").map((p) => ({ label: <Option name={p.name} colors={swatchOf(p)} />, checked: current === p.id, onSelect: () => choose(p.id) })),
  ];

  return (
    <>
      <button
        ref={btn}
        type="button"
        aria-label="Temas"
        title="Temas"
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className={cn("fz-winbtn flex h-full w-[46px] shrink-0 items-center justify-center text-fg/90 transition-colors hover:bg-fg/8 active:bg-fg/5", open && "bg-fg/8", className)}
      >
        <IconPalette size={16} strokeWidth={1.5} />
      </button>
      <Menu open={open} onClose={() => setOpen(false)} anchor={btn.current} items={items} label="Temas" width={236} />
    </>
  );
}
