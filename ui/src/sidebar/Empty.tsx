// Estados vazios e esqueleto de carregamento dos painéis da esquerda.
import type { IconComponent } from "@/icons";

export function Empty({ icon: Icon, title, text }: { icon: IconComponent; title: string; text?: string }) {
  return (
    <div className="flex flex-1 flex-col items-center px-8 pt-16 text-center">
      <Icon size={30} strokeWidth={1.4} className="text-muted/70" />
      <div className="mt-3 text-[15px] text-fg">{title}</div>
      {text && <div className="mt-1 text-[13px] text-muted">{text}</div>}
    </div>
  );
}

export function SkeletonList() {
  return (
    <div className="flex flex-col px-[23px] pt-1" aria-busy="true" aria-label="Carregando conversas">
      {Array.from({ length: 9 }, (_, i) => (
        <div key={i} className="flex h-[76px] items-center gap-[14px]">
          <div className="fz-skeleton h-12 w-12 shrink-0 rounded-full" />
          <div className="flex flex-1 flex-col gap-2.5">
            <div className="fz-skeleton h-3 rounded-full" style={{ width: `${45 + ((i * 29) % 35)}%` }} />
            <div className="fz-skeleton h-2.5 rounded-full" style={{ width: `${60 + ((i * 17) % 30)}%` }} />
          </div>
        </div>
      ))}
    </div>
  );
}

