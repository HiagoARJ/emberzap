/**
 * Editor do fundo das conversas, usado nas Configurações (padrão de cada tema) e no diálogo
 * "Papel de parede…" de uma conversa.
 *
 *   <BackgroundEditor value={bg} theme="dark" onChange={(bg, opts) => …} veilLabel="Escurecer" />
 *
 * `theme` escolhe os presets e os tokens da prévia (a prévia do tema claro mostra as bolhas
 * claras mesmo com o app no escuro). `onChange` recebe o fundo já normalizado; arrastar controle
 * manda `{ defer: true }` para a gravação ser agrupada.
 */
import { useState, type ReactNode } from "react";
import { BACKGROUND_PRESETS, BLUR_MAX, CUSTOM_START, DIM_MAX, backgroundFill, normalizeBackground, sameLook, type BackgroundTheme } from "@/chat/background";
import { ChatBackdrop } from "@/chat/ChatBackdrop";
import { ColorInput, Segmented, Slider, Switch } from "@/components/controls";
import { Spinner } from "@/components/Spinner";
import { Tooltip } from "@/components/Tooltip";
import { IconBlur, IconCheck, IconContrast, IconImagePlus, IconReset, IconStatusRead, type IconComponent } from "@/icons";
import { cn } from "@/lib/cn";
import { api } from "@/lib/ipc";
import type { ChatBackground } from "@/lib/types";
import { reportError } from "@/stores/notify";
import { useSettings, type UpdateOptions } from "@/stores/settings";
import { pickImage } from "./files";

export interface BackgroundEditorProps {
  value: ChatBackground;
  theme: BackgroundTheme;
  onChange: (bg: ChatBackground, opts?: UpdateOptions) => void;
  /** Rótulo do véu: "Escurecer" no escuro, "Clarear" no claro. */
  veilLabel: string;
  /** Ações abaixo dos controles (Restaurar padrão / Usar o padrão). */
  actions?: ReactNode;
  /** Nome e subtítulo no cabeçalho da prévia (a conversa, no editor por conversa). */
  previewName?: string;
  previewSubtitle?: string | null;
}

type CustomKind = "solid" | "gradient";

export function BackgroundEditor({ value, theme, onChange, veilLabel, actions, previewName, previewSubtitle }: BackgroundEditorProps) {
  const [busy, setBusy] = useState(false);
  // Última imagem usada, para voltar a ela depois de experimentar um preset.
  const [lastImage, setLastImage] = useState<Pick<ChatBackground, "imagePath" | "imageUrl"> | null>(
    value.kind === "image" ? { imagePath: value.imagePath, imageUrl: value.imageUrl } : null,
  );
  const image = value.kind === "image" ? { imagePath: value.imagePath, imageUrl: value.imageUrl } : lastImage;

  const change = (patch: Partial<ChatBackground>, opts?: UpdateOptions) => onChange(normalizeBackground({ ...value, ...patch }), opts);

  const custom = value.kind === "solid" || value.kind === "gradient";
  const [c1, c2] = [value.color ?? CUSTOM_START[theme][0], value.color2 ?? CUSTOM_START[theme][1]];
  const customKind: CustomKind = value.kind === "gradient" ? "gradient" : "solid";

  const setCustom = (kind: CustomKind, patch: Partial<ChatBackground> = {}, opts?: UpdateOptions) =>
    change({ kind, color: c1, color2: kind === "gradient" ? c2 : value.color2, ...patch }, opts);

  const chooseImage = async () => {
    setBusy(true);
    try {
      const path = await pickImage("Escolher papel de parede");
      if (!path) return;
      const file = await api.importBackground(path);
      useSettings.getState().rememberFile(file.path, file.url);
      setLastImage({ imagePath: file.path, imageUrl: file.url });
      change({ kind: "image", imagePath: file.path, imageUrl: file.url, doodles: false, dim: theme === "dark" ? 25 : 10, blur: 0 });
    } catch (e) {
      reportError("background", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex gap-5">
      <BackgroundPreview background={value} theme={theme} name={previewName} subtitle={previewSubtitle} />

      <div className="flex min-w-0 flex-1 flex-col gap-4">
        <div role="radiogroup" aria-label="Fundos prontos" className="grid grid-cols-7 gap-2">
          {BACKGROUND_PRESETS[theme].map((p) => (
            <Swatch
              key={p.id}
              label={p.label}
              selected={sameLook(value, p.background)}
              theme={theme}
              fill={backgroundFill(p.background)}
              onSelect={() => change({ ...p.background, dim: value.kind === "image" ? 0 : value.dim, doodles: value.kind === "image" ? true : value.doodles, blur: 0 })}
            />
          ))}
          {image?.imageUrl && (
            <Swatch
              label="Sua imagem"
              selected={value.kind === "image"}
              theme={theme}
              fill={null}
              imageUrl={image.imageUrl}
              onSelect={() => change({ kind: "image", ...image })}
            />
          )}
          <Tooltip content="Imagem própria…" className="flex">
            <button
              type="button"
              aria-label="Imagem própria…"
              disabled={busy}
              onClick={() => void chooseImage()}
              className="flex aspect-square w-full items-center justify-center rounded-xl border border-dashed border-muted/50 text-muted transition-colors hover:border-accent hover:bg-accent-soft hover:text-accent disabled:opacity-60"
            >
              {busy ? <Spinner size={18} /> : <IconImagePlus size={20} />}
            </button>
          </Tooltip>
        </div>

        <div className="flex flex-wrap items-center gap-3">
          <span className={cn("text-[13px]", custom ? "text-fg" : "text-muted")}>Cor própria</span>
          <Segmented<CustomKind>
            label="Tipo de cor própria"
            value={customKind}
            onChange={(k) => setCustom(k)}
            options={[
              { value: "solid", label: "Sólida" },
              { value: "gradient", label: "Degradê" },
            ]}
          />
          <div className={cn("flex items-center gap-2 transition-opacity", !custom && "opacity-60")}>
            <ColorInput label={customKind === "gradient" ? "Primeira cor" : "Cor"} value={c1} onChange={(color) => setCustom(customKind, { color }, { defer: true })} />
            {customKind === "gradient" && <ColorInput label="Segunda cor" value={c2} onChange={(color2) => setCustom("gradient", { color2 }, { defer: true })} />}
          </div>
        </div>
        {value.kind === "gradient" && (
          <ControlRow label="Ângulo" icon={IconReset}>
            <Slider
              label="Ângulo do degradê"
              min={0}
              max={355}
              step={5}
              value={value.angle - (value.angle % 5)}
              format={(v) => `${v}°`}
              onChange={(angle) => change({ angle }, { defer: true })}
            />
          </ControlRow>
        )}

        <div className="flex flex-col gap-2.5">
          <ControlRow label={veilLabel} icon={IconContrast}>
            <Slider label={veilLabel} min={0} max={DIM_MAX} step={5} value={value.dim} format={(v) => `${v}%`} onChange={(dim) => change({ dim }, { defer: true })} />
          </ControlRow>
          <ControlRow label="Desfoque" icon={IconBlur} hint={value.kind !== "image" ? "Só para imagem" : undefined}>
            <Slider
              label="Desfoque da imagem"
              min={0}
              max={BLUR_MAX}
              value={value.blur}
              disabled={value.kind !== "image"}
              format={(v) => `${v} px`}
              onChange={(blur) => change({ blur }, { defer: true })}
            />
          </ControlRow>
          <div className="flex items-center justify-between gap-3 pt-0.5">
            <div>
              <div className="text-[14px] text-fg">Desenhos</div>
              <div className="text-[12px] text-muted">Padrão discreto de ícones sobre o fundo.</div>
            </div>
            <Switch label="Desenhos sobre o fundo" checked={value.doodles} onChange={(doodles) => change({ doodles })} />
          </div>
        </div>

        {actions && <div className="flex items-center gap-2 pt-1">{actions}</div>}
      </div>
    </div>
  );
}

function ControlRow({ label, hint, icon: Icon, children }: { label: string; hint?: string; icon?: IconComponent; children: ReactNode }) {
  return (
    <div className="flex items-center gap-3">
      <div className="flex w-[104px] shrink-0 items-center gap-2">
        {Icon && <Icon size={16} className="shrink-0 text-muted" />}
        <div className="min-w-0">
          <div className="text-[13px] leading-tight text-fg">{label}</div>
          {hint && <div className="text-[11px] leading-tight text-muted">{hint}</div>}
        </div>
      </div>
      <div className="min-w-0 flex-1">{children}</div>
    </div>
  );
}

function Swatch({
  label,
  selected,
  theme,
  fill,
  imageUrl,
  onSelect,
}: {
  label: string;
  selected: boolean;
  theme: BackgroundTheme;
  fill: string | null;
  imageUrl?: string | null;
  onSelect: () => void;
}) {
  return (
    <Tooltip content={label} className="flex">
      <button
        type="button"
        role="radio"
        aria-checked={selected}
        aria-label={label}
        onClick={onSelect}
        className={cn(
          `fz-theme-${theme} relative aspect-square w-full overflow-hidden rounded-xl bg-[var(--chat-bg)] transition-[box-shadow,transform] hover:scale-[1.04]`,
          selected
            ? "shadow-[0_0_0_2px_var(--panel),0_0_0_4px_var(--accent)]"
            : "shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--text)_14%,transparent)]",
        )}
        style={fill ? { background: fill } : undefined}
      >
        {imageUrl && <img src={imageUrl} alt="" draggable={false} className="absolute inset-0 h-full w-full object-cover" />}
        {!fill && !imageUrl && <span className="fz-doodles fz-doodles-mini" />}
        {/* Duas bolhas em miniatura: dá para ver o contraste com o fundo antes de escolher. */}
        <span className="absolute top-[22%] left-[14%] h-[13%] w-[46%] rounded-[3px] bg-[var(--bubble-in)] shadow-[0_1px_0.5px_rgb(11_20_26/0.18)]" />
        <span className="absolute top-[45%] right-[14%] h-[13%] w-[40%] rounded-[3px] bg-[var(--bubble-out)] shadow-[0_1px_0.5px_rgb(11_20_26/0.18)]" />
        {selected && (
          <span className="absolute right-1 bottom-1 flex h-4 w-4 items-center justify-center rounded-full bg-accent text-on-accent">
            <IconCheck size={12} strokeWidth={2.5} />
          </span>
        )}
      </button>
    </Tooltip>
  );
}

/** Mini conversa sobre o fundo, com os tokens do tema da aba. */
export function BackgroundPreview({
  background,
  theme,
  name = "Ana Beatriz",
  subtitle = "online",
  className,
}: {
  background: ChatBackground;
  theme: BackgroundTheme;
  name?: string;
  subtitle?: string | null;
  className?: string;
}) {
  return (
    <div
      className={cn(`fz-theme-${theme} fz-preview relative flex h-[300px] w-[196px] shrink-0 flex-col overflow-hidden rounded-2xl text-[var(--text)]`, className)}
      aria-label="Prévia do fundo"
      role="img"
    >
      <div className="relative z-[1] flex h-10 shrink-0 items-center gap-2 bg-[var(--surface)] px-2.5">
        <span className="h-6 w-6 rounded-full bg-[linear-gradient(135deg,#53bdeb,#00a884)]" />
        <span className="min-w-0">
          <span className="block truncate text-[11.5px] leading-tight font-medium">{name}</span>
          {subtitle && <span className="block text-[10px] leading-tight text-[var(--text-muted)]">{subtitle}</span>}
        </span>
      </div>
      <div className="relative min-h-0 flex-1">
        <ChatBackdrop background={background} className="fz-backdrop-mini" />
        <div className="relative flex h-full flex-col justify-end gap-1 px-2 pb-2">
          <div className="mx-auto mb-0.5 rounded-md bg-[var(--chip-bg)] px-2 py-0.5 text-[9.5px] text-[var(--text-muted)] shadow-sm">Hoje</div>
          <PreviewBubble side="in" time="10:41">
            Oi! Viu o fundo novo? 😄
          </PreviewBubble>
          <PreviewBubble side="out" time="10:42">
            Vi! Ficou bem mais bonito
          </PreviewBubble>
          <PreviewBubble side="in" time="10:42">
            E dá pra ler tudo direitinho
          </PreviewBubble>
          <PreviewBubble side="out" time="10:43">
            Perfeito 👍
          </PreviewBubble>
        </div>
      </div>
      <div className="relative z-[1] flex h-9 shrink-0 items-center gap-1.5 bg-[var(--surface)] px-2">
        <span className="h-6 flex-1 rounded-full bg-[color-mix(in_srgb,var(--text)_8%,transparent)] px-2.5 text-[10px] leading-6 text-[var(--text-muted)]">Mensagem</span>
        <span className="h-6 w-6 rounded-full bg-[#00a884]" />
      </div>
    </div>
  );
}

function PreviewBubble({ side, time, children }: { side: "in" | "out"; time: string; children: ReactNode }) {
  const out = side === "out";
  return (
    <div
      className={cn(
        "max-w-[82%] rounded-lg px-2 pt-1 pb-0.5 text-[11px] leading-[15px] shadow-[0_1px_0.5px_rgb(11_20_26/0.13)]",
        out ? "self-end rounded-tr-sm bg-[var(--bubble-out)]" : "self-start rounded-tl-sm bg-[var(--bubble-in)]",
      )}
    >
      {children}
      <span className="float-right mt-1 ml-2 flex items-center gap-0.5 text-[8.5px] leading-none text-[var(--meta)]">
        {time}
        {out && <IconStatusRead size={11} className="text-[var(--read-tick)]" />}
      </span>
    </div>
  );
}
