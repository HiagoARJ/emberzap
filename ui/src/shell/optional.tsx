/**
 * Telas de outros agentes que a casca monta (Status, Canais, Ligações, Mídia), carregadas sob
 * demanda e só se existirem.
 *
 * `import.meta.glob` não falha quando o arquivo ainda não existe (devolve `{}`), então a casca
 * compila e roda enquanto `ui/src/status`, `channels`, `calls` e `media` são escritos; cada um vira
 * um bloco separado do build (carregado na primeira vez que a seção abre — a abertura do app não
 * paga por eles). Sem o módulo, ou sem o componente exportado, aparece o substituto.
 */
import { lazy, Suspense, type ComponentType, type ReactNode } from "react";
import { Spinner } from "@/components/Spinner";
import type { Jid, MessageKey } from "@/lib/types";

type Loader = () => Promise<unknown>;

const STATUS = import.meta.glob(["../status/index.ts", "../status/index.tsx"]);
const CHANNELS = import.meta.glob(["../channels/index.ts", "../channels/index.tsx"]);
const CALLS = import.meta.glob(["../calls/index.ts", "../calls/index.tsx"]);
const MEDIA = import.meta.glob(["../media/index.ts", "../media/index.tsx"]);

function firstLoader(mods: Record<string, Loader>): Loader | null {
  return Object.values(mods)[0] ?? null;
}

/** O módulo existe (sem carregá-lo)? */
export const hasModule = {
  status: !!firstLoader(STATUS),
  channels: !!firstLoader(CHANNELS),
  calls: !!firstLoader(CALLS),
  media: !!firstLoader(MEDIA),
};

function optional<P extends object>(mods: Record<string, Loader>, name: string, Fallback: ComponentType<P>): ComponentType<P> {
  const load = firstLoader(mods);
  if (!load) return Fallback;
  return lazy(async () => {
    try {
      const m = (await load()) as Record<string, unknown>;
      const C = m[name] as ComponentType<P> | undefined;
      return { default: C ?? Fallback };
    } catch (e) {
      console.warn(`emberzap: não deu para carregar ${name}`, e);
      return { default: Fallback };
    }
  });
}

export function Loading() {
  return (
    <div className="flex flex-1 items-center justify-center" role="status" aria-label="Carregando">
      <Spinner size={20} className="text-accent" />
    </div>
  );
}

/** Envolve um componente opcional no Suspense da casca. */
export function Optional({ children, fallback }: { children: ReactNode; fallback?: ReactNode }) {
  return <Suspense fallback={fallback ?? <Loading />}>{children}</Suspense>;
}

export interface PanelProps {
  onOpenChat: (jid: Jid) => void;
}

export interface MediaGalleryProps {
  onClose: () => void;
  chat?: Jid | null;
  chatName?: string;
  onOpenMessage: (key: MessageKey) => void;
}

/* Substitutos enquanto os módulos não existem. TODO: somem sozinhos quando cada agente publicar
   o seu `index.ts` (status/channels/calls/media). */
const Nothing = () => null;

export interface PendingProps {
  icon: ComponentType<{ size?: number; strokeWidth?: number; className?: string }>;
  title: string;
  text: string;
}

export function PendingPanel({ icon: Icon, title, text }: PendingProps) {
  return (
    <div className="flex flex-1 flex-col items-center px-10 pt-24 text-center">
      <span className="flex h-16 w-16 items-center justify-center rounded-full bg-surface text-muted">
        <Icon size={28} strokeWidth={1.6} />
      </span>
      <div className="mt-4 text-[16px] text-fg">{title}</div>
      <div className="mt-1.5 text-[13.5px] leading-relaxed text-muted">{text}</div>
    </div>
  );
}

export type StatusPanelProps = PanelProps & { mountOverlays?: boolean };
export const lazyStatusPanel = (fallback: ComponentType<StatusPanelProps>) => optional<StatusPanelProps>(STATUS, "StatusPanel", fallback);
/** Visualizador e editores de status, na raiz (continuam abertos ao trocar de seção). */
export const StatusOverlays = optional<PanelProps>(STATUS, "StatusOverlays", Nothing);
export const lazyChannelsPanel = (fallback: ComponentType<PanelProps>) => optional<PanelProps>(CHANNELS, "ChannelsPanel", fallback);
export const lazyCallsPanel = (fallback: ComponentType<PanelProps>) => optional<PanelProps>(CALLS, "CallsPanel", fallback);
export const lazyCallsHome = (fallback: ComponentType<PanelProps>) => optional<PanelProps>(CALLS, "CallsHome", fallback);
export const CallOverlay = optional<object>(CALLS, "CallOverlay", Nothing);
export const lazyMediaGallery = (fallback: ComponentType<MediaGalleryProps>) => optional<MediaGalleryProps>(MEDIA, "MediaGallery", fallback);
