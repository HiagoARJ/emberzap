// Galeria dos ícones do emberzap (só para conferência visual; não entra no app).
// Abra com o Vite rodando: http://localhost:1430/src/icons/gallery.html
//   ?theme=dark | ?theme=light   mostra só um tema
//   ?zoom=1                      cada ícone a 96 px sobre a grade de 24
//   ?only=app                    só a seção do ícone do app, variantes e bandeja
//   ?only=icons                  só a grade de ícones
// Ícones "compostos" (o lucide não tem o conceito) ficam com borda e selo âmbar.
import { StrictMode, type CSSProperties, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import * as Catalog from "./index";
import { APP_ICON_PREVIEWS, AppLogo, BubbleTail, type IconComponent, type IconSource } from "./index";
import trayDark from "./app/tray-dark.svg?url";
import trayDarkUnread from "./app/tray-dark-unread.svg?url";
import trayLight from "./app/tray-light.svg?url";
import trayLightUnread from "./app/tray-light-unread.svg?url";

interface Palette {
  name: string;
  bg: string;
  panel: string;
  chat: string;
  surface: string;
  text: string;
  muted: string;
  accent: string;
  bubbleIn: string;
  bubbleOut: string;
  readTick: string;
  danger: string;
  divider: string;
  taskbar: string;
  trayIcon: string;
  trayIconUnread: string;
}

const DARK: Palette = {
  name: "Escuro",
  bg: "#0b141a",
  panel: "#111b21",
  chat: "#0b141a",
  surface: "#202c33",
  text: "#e9edef",
  muted: "#8696a0",
  accent: "#00a884",
  bubbleIn: "#202c33",
  bubbleOut: "#005c4b",
  readTick: "#53bdeb",
  danger: "#f15c6d",
  divider: "#222d34",
  taskbar: "#1c1c1c",
  trayIcon: trayLight,
  trayIconUnread: trayLightUnread,
};
const LIGHT: Palette = {
  name: "Claro",
  bg: "#f0f2f5",
  panel: "#ffffff",
  chat: "#efeae2",
  surface: "#f0f2f5",
  text: "#111b21",
  muted: "#667781",
  accent: "#00a884",
  bubbleIn: "#ffffff",
  bubbleOut: "#d9fdd3",
  readTick: "#027eb5",
  danger: "#ea0038",
  divider: "#e9edef",
  taskbar: "#eeeeee",
  trayIcon: trayDark,
  trayIconUnread: trayDarkUnread,
};

// Nomes exportados agrupados por desenho (aliases aparecem juntos).
type SourcedIcon = IconComponent & { source?: IconSource };
const groups: { names: string[]; C: SourcedIcon }[] = [];
for (const [name, value] of Object.entries(Catalog)) {
  if (!name.startsWith("Icon") || typeof value !== "function") continue;
  const C = value as SourcedIcon;
  const g = groups.find((x) => x.C === C);
  if (g) g.names.push(name);
  else groups.push({ names: [name], C });
}
const composedCount = groups.filter((g) => g.C.source?.composed).length;
const COMPOSED = "#e0a526";

const params = new URLSearchParams(location.search);
const themeParam = params.get("theme");
const zoom = params.get("zoom") === "1";
const only = params.get("only");
const palettes = themeParam === "dark" ? [DARK] : themeParam === "light" ? [LIGHT] : [DARK, LIGHT];
const SIZES = [16, 20, 24, 32];

const font: CSSProperties = { fontFamily: '"Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif' };

function Section({ title, p, children }: { title: string; p: Palette; children: ReactNode }) {
  return (
    <section style={{ background: p.panel, color: p.text, padding: "16px 20px 20px", borderBottom: `1px solid ${p.divider}` }}>
      <h2 style={{ margin: "0 0 12px", fontSize: 15, fontWeight: 600 }}>
        {title} <span style={{ color: p.muted, fontWeight: 400 }}>· tema {p.name.toLowerCase()}</span>
      </h2>
      {children}
    </section>
  );
}

function IconGrid({ p }: { p: Palette }) {
  return (
    <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(128px, 1fr))", gap: 4 }}>
      {groups.map(({ names, C }) => {
        const comp = C.source?.composed;
        return (
          <div
            key={names[0]}
            title={comp ? `composto: ${comp}` : `lucide: ${C.source?.lucide}`}
            style={{
              position: "relative",
              padding: "8px 6px 6px",
              borderRadius: 8,
              background: p.surface,
              boxShadow: comp ? `inset 0 0 0 1.5px ${COMPOSED}` : undefined,
            }}
          >
            {comp && (
              <span style={{ position: "absolute", top: 3, right: 4, fontSize: 8.5, fontWeight: 700, color: COMPOSED, letterSpacing: 0.3 }}>
                COMPOSTO
              </span>
            )}
            <div style={{ display: "flex", alignItems: "flex-end", justifyContent: "center", gap: 7, height: 34, marginTop: comp ? 6 : 0 }}>
              {SIZES.map((s) => (
                <C key={s} size={s} />
              ))}
            </div>
            <div style={{ marginTop: 6, fontSize: 10.5, lineHeight: 1.25, textAlign: "center", color: p.text, wordBreak: "break-word" }}>
              {names.map((n) => n.replace(/^Icon/, "")).join(" = ")}
            </div>
            <div style={{ fontSize: 9.5, lineHeight: 1.2, textAlign: "center", color: comp ? COMPOSED : p.muted, wordBreak: "break-word" }}>
              {comp ? `← ${C.source?.lucide}` : C.source?.lucide}
            </div>
          </div>
        );
      })}
    </div>
  );
}

function ZoomGrid({ p }: { p: Palette }) {
  // grade de 24 unidades a 4 px por unidade
  const grid: CSSProperties = {
    width: 96,
    height: 96,
    backgroundImage: `linear-gradient(${p.divider} 1px, transparent 1px), linear-gradient(90deg, ${p.divider} 1px, transparent 1px)`,
    backgroundSize: "4px 4px",
    outline: `1px solid ${p.muted}`,
  };
  return (
    <div style={{ display: "flex", flexWrap: "wrap", gap: 10 }}>
      {groups.map(({ names, C }) => (
        <div key={names[0]} style={{ width: 104, textAlign: "center", fontSize: 10, color: p.muted }}>
          <div style={{ ...grid, color: p.text, outline: C.source?.composed ? `1.5px solid ${COMPOSED}` : grid.outline }}>
            <C size={96} />
          </div>
          <span style={{ color: C.source?.composed ? COMPOSED : undefined }}>{names[0]!.replace(/^Icon/, "")}</span>
        </div>
      ))}
    </div>
  );
}

function Bubble({ p, out, children }: { p: Palette; out: boolean; children: ReactNode }) {
  const bg = out ? p.bubbleOut : p.bubbleIn;
  return (
    <div style={{ display: "flex", justifyContent: out ? "flex-end" : "flex-start", padding: "0 9px" }}>
      <div
        style={{
          position: "relative",
          background: bg,
          color: p.text,
          padding: "6px 8px 6px 9px",
          borderRadius: 8,
          [out ? "borderTopRightRadius" : "borderTopLeftRadius"]: 0,
          maxWidth: 420,
          fontSize: 14,
          boxShadow: "0 1px 0.5px rgb(11 20 26 / 0.13)",
        }}
      >
        <BubbleTail side={out ? "right" : "left"} style={{ position: "absolute", top: 0, [out ? "right" : "left"]: -9, color: bg }} />
        {children}
      </div>
    </div>
  );
}

function Meta({ p, children }: { p: Palette; children?: ReactNode }) {
  return (
    <span style={{ display: "inline-flex", alignItems: "center", gap: 3, marginLeft: 10, fontSize: 11, color: p.muted, verticalAlign: "-3px" }}>
      12:41 {children}
    </span>
  );
}

function Messages({ p }: { p: Palette }) {
  const tick = { size: 16 };
  return (
    <div style={{ background: p.chat, borderRadius: 8, padding: "12px 0", display: "grid", gap: 6 }}>
      <Bubble p={p} out={false}>
        <div style={{ display: "flex", alignItems: "center", gap: 4, color: p.muted, fontSize: 12, fontStyle: "italic" }}>
          <Catalog.IconForwarded size={14} /> Encaminhada
        </div>
        Mensagem recebida com rabicho à esquerda
        <Meta p={p} />
      </Bubble>
      <Bubble p={p} out>
        Pendente <Meta p={p}><Catalog.IconStatusPending {...tick} /></Meta>
      </Bubble>
      <Bubble p={p} out>
        Enviada <Meta p={p}><Catalog.IconStatusSent {...tick} /></Meta>
      </Bubble>
      <Bubble p={p} out>
        Entregue <Meta p={p}><Catalog.IconStatusDelivered {...tick} /></Meta>
      </Bubble>
      <Bubble p={p} out>
        Lida <Meta p={p}><Catalog.IconStatusRead {...tick} style={{ color: p.readTick }} /></Meta>
      </Bubble>
      <Bubble p={p} out>
        Falhou <Meta p={p}><Catalog.IconStatusFailed {...tick} style={{ color: p.danger }} /></Meta>
      </Bubble>
      <Bubble p={p} out={false}>
        <span style={{ display: "inline-flex", alignItems: "center", gap: 6, color: p.muted, fontStyle: "italic" }}>
          <Catalog.IconRevoked size={16} /> Esta mensagem foi apagada
        </span>
        <Meta p={p} />
      </Bubble>
      <div style={{ display: "flex", gap: 14, padding: "4px 18px", color: p.muted, fontSize: 13, alignItems: "center", flexWrap: "wrap" }}>
        <span>Lista de conversas (14 px):</span>
        {[
          Catalog.IconStatusRead,
          Catalog.IconVoiceNote,
          Catalog.IconImage,
          Catalog.IconVideo,
          Catalog.IconDocument,
          Catalog.IconSticker,
          Catalog.IconGif,
          Catalog.IconPoll,
          Catalog.IconLocation,
          Catalog.IconContactCard,
          Catalog.IconViewOnce,
          Catalog.IconViewOnceOpened,
          Catalog.IconDisappearing,
          Catalog.IconMissedCall,
          Catalog.IconPin,
          Catalog.IconMuted,
          Catalog.IconMention,
          Catalog.IconDraft,
        ].map((C, i) => (
          <C key={i} size={14} />
        ))}
        <span style={{ marginLeft: 8, background: p.accent, color: p.panel, borderRadius: 999, fontSize: 11, fontWeight: 700, padding: "1px 6px" }}>3</span>
      </div>
    </div>
  );
}

function AppIcons({ p }: { p: Palette }) {
  return (
    <div style={{ display: "flex", alignItems: "flex-end", gap: 18, flexWrap: "wrap" }}>
      {[16, 20, 24, 32, 48, 64, 128, 256].map((s) => (
        <figure key={s} style={{ margin: 0, textAlign: "center", fontSize: 11, color: p.muted }}>
          <AppLogo size={s} />
          <figcaption>{s}</figcaption>
        </figure>
      ))}
      <div style={{ marginLeft: 12 }}>
        <div style={{ fontSize: 11, color: p.muted, marginBottom: 6 }}>Bandeja (16 · 20 · 24 · 32), normal e com não lidas</div>
        <div style={{ display: "flex", alignItems: "center", gap: 14, background: p.taskbar, padding: "10px 14px", borderRadius: 6 }}>
          {[16, 20, 24, 32].map((s) => (
            <img key={s} src={p.trayIcon} width={s} height={s} alt="" />
          ))}
          <span style={{ width: 1, height: 24, background: p.muted, opacity: 0.4 }} />
          {[16, 20, 24, 32].map((s) => (
            <img key={s} src={p.trayIconUnread} width={s} height={s} alt="" />
          ))}
        </div>
      </div>
    </div>
  );
}

const VARIANT_LABELS: Record<keyof typeof APP_ICON_PREVIEWS, string> = {
  default: "Padrão",
  classic: "Clássico",
  graphite: "Grafite",
  light: "Claro",
  ocean: "Oceano",
  sunset: "Pôr do sol",
  mono: "Mono",
};

function AppVariants({ p }: { p: Palette }) {
  return (
    <div style={{ display: "flex", gap: 22, flexWrap: "wrap", alignItems: "flex-end" }}>
      {(Object.keys(APP_ICON_PREVIEWS) as (keyof typeof APP_ICON_PREVIEWS)[]).map((id) => (
        <figure key={id} style={{ margin: 0, textAlign: "center", fontSize: 11, color: p.muted }}>
          <div style={{ display: "flex", alignItems: "flex-end", gap: 8 }}>
            {[24, 32, 48, 96].map((s) => (
              <img key={s} src={APP_ICON_PREVIEWS[id]} width={s} height={s} alt="" />
            ))}
          </div>
          <figcaption style={{ marginTop: 4 }}>
            <span style={{ color: p.text }}>{VARIANT_LABELS[id]}</span> · {id}
          </figcaption>
        </figure>
      ))}
    </div>
  );
}

function Gallery() {
  const uniques = groups.length;
  const names = groups.reduce((n, g) => n + g.names.length, 0);
  return (
    <div style={{ ...font, background: palettes[0]!.bg, minHeight: "100vh" }}>
      <header style={{ padding: "14px 20px", background: palettes[0]!.panel, color: palettes[0]!.text, display: "flex", alignItems: "center", gap: 12 }}>
        <AppLogo size={32} />
        <div>
          <div style={{ fontSize: 17, fontWeight: 600 }}>emberzap · ícones</div>
          <div style={{ fontSize: 12, color: palettes[0]!.muted }}>
            {uniques} desenhos ({uniques - composedCount} do lucide, {composedCount} compostos), {names} nomes exportados · tamanhos 16 / 20 / 24 / 32 px
          </div>
        </div>
      </header>
      {palettes.map((p) => (
        <div key={p.name}>
          {only !== "icons" && (
            <>
              <Section title="Ícone do app e bandeja" p={p}>
                <AppIcons p={p} />
              </Section>
              <Section title="Variantes do ícone do programa" p={p}>
                <AppVariants p={p} />
              </Section>
            </>
          )}
          {only !== "app" && (
            <>
              {only !== "icons" && (
                <Section title="Bolhas, rabicho e status de mensagem" p={p}>
                  <Messages p={p} />
                </Section>
              )}
              <Section title={zoom ? "Ícones a 96 px sobre a grade 24" : "Ícones (lucide; borda âmbar = composto)"} p={p}>
                {zoom ? <ZoomGrid p={p} /> : <IconGrid p={p} />}
              </Section>
            </>
          )}
        </div>
      ))}
    </div>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Gallery />
  </StrictMode>,
);
