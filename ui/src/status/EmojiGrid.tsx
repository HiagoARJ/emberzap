/**
 * Seletor de emoji compacto (popover) das seções Status/Canais.
 *
 *   <EmojiGrid onPick={(e) => …} onClose={…} className="absolute bottom-14 left-0" dark? />
 *
 * Lista curta e fixa (os mais usados): leve, sem busca. Esc e clique fora fecham.
 */
import { useEffect, useRef } from "react";
import { cn } from "@/lib/cn";

const EMOJI = (
  "😀 😂 🤣 😊 😍 🥰 😘 😎 🤩 🥳 😇 🙂 😉 😋 🤔 🤗 😴 😮 😢 😭 😡 🤯 😱 🙄 " +
  "👍 👏 🙌 🙏 💪 👋 🤝 ✌️ 👌 🤞 ❤️ 🧡 💛 💚 💙 💜 🖤 💔 🔥 ✨ 🎉 🎂 " +
  "☀️ 🌙 ⭐ 🌈 🌊 🌸 🌻 🍀 ☕ 🍕 🍔 🍰 🍺 ⚽ 🎵 📷 ✈️ 🏖️ 🏃 🚗 💯 ✅ ❌ ⚡"
).split(" ");

export function EmojiGrid({ onPick, onClose, className, dark }: { onPick: (e: string) => void; onClose: () => void; className?: string; dark?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;

  useEffect(() => {
    const onDown = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) closeRef.current();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      closeRef.current();
    };
    // No próximo quadro: o clique que abriu não pode fechar.
    const t = setTimeout(() => window.addEventListener("pointerdown", onDown, true), 0);
    window.addEventListener("keydown", onKey, true);
    return () => {
      clearTimeout(t);
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("keydown", onKey, true);
    };
  }, []);

  return (
    <div
      ref={ref}
      role="dialog"
      aria-label="Emojis"
      className={cn("z-[70] grid w-[320px] grid-cols-8 gap-0.5 rounded-xl p-2", dark ? "bg-[#233138] shadow-[0_12px_32px_-8px_rgb(0_0_0/0.6)]" : "fz-popover", className)}
      onPointerDown={(e) => e.stopPropagation()}
    >
      {EMOJI.map((e) => (
        <button
          key={e}
          type="button"
          aria-label={e}
          onClick={() => onPick(e)}
          className={cn("fz-st-emoji flex h-9 w-9 items-center justify-center rounded-lg text-[22px] leading-none", dark ? "hover:bg-white/10" : "hover:bg-surface-hover")}
        >
          {e}
        </button>
      ))}
    </div>
  );
}
