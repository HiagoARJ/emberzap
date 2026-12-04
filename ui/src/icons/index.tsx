// Catálogo único de ícones da interface. Telas importam só daqui, pelo nome; o
// desenho de cada um pode mudar sem tocar em quem usa.
//
// Base: lucide (`lucide-react` 0.544, ISC). Cada `IconXxx` embrulha o ícone lucide
// equivalente com os padrões do emberzap: `size` 20, traço 1.75, `aria-hidden`.
// Onde o lucide não tem o conceito, o desenho é "composto" no mesmo estilo (grade 24,
// traço escalável, pontas e junções redondas, sem preenchimento salvo onde o lucide
// também usa) por `createLucideIcon`, de preferência reaproveitando caminhos de ícones
// lucide; esses levam o comentário "composto: …" e aparecem destacados na galeria.
//
// Traço: 1.75 em geral; os status de mensagem (✓, ✓✓, relógio, erro) usam 2.25 porque
// aparecem a 14–16 px, onde 1.75 vira um fio de ~1 px (2.25 dá ~1,4 px a 16 px).
// A galeria (`ui/src/icons/gallery.html`) mostra todos, com o lucide de origem de cada nome.
import * as L from "lucide-react";
import { createLucideIcon, type IconNode, type LucideIcon } from "lucide-react";
import type { SVGProps } from "react";
import type { AppIconId } from "../lib/types";
// Marca do EmberZap (Emblema Z): PNG gerado do original em `src-tauri/icons/emberzap-1024.png`.
import appLogoUrl from "./app/emberzap.png?url";
import appLogoSmallUrl from "./app/emberzap-64.png?url";
import appIconDefault from "./app/variants/default.png?url";
import appIconClassic from "./app/variants/classic.svg?url";
import appIconGraphite from "./app/variants/graphite.svg?url";
import appIconLight from "./app/variants/light.svg?url";
import appIconOcean from "./app/variants/ocean.svg?url";
import appIconSunset from "./app/variants/sunset.svg?url";
import appIconMono from "./app/variants/mono.svg?url";

export interface IconProps extends Omit<SVGProps<SVGSVGElement>, "ref"> {
  /** Lado em px (padrão 20). */
  size?: number;
  strokeWidth?: number;
}

export type IconComponent = (props: IconProps) => React.JSX.Element;

/** Metadados de origem (a galeria usa). */
export interface IconSource {
  /** Nome do ícone lucide de origem (kebab-case), ou o principal usado na composição. */
  lucide: string;
  /** Presente quando o desenho foi composto (o lucide não tem o conceito). */
  composed?: string;
}

const STROKE = 1.75;
/** Status de mensagem: traço mais firme para 14–16 px. */
const STATUS_STROKE = 2.25;

interface Options {
  strokeWidth?: number;
  /** Preenchimento padrão (play, pausa, estrela cheia), como o lucide recomenda. */
  fill?: string;
  composed?: string;
}

function lucideName(Lc: LucideIcon): string {
  return (Lc.displayName ?? "")
    .replace(/([a-z0-9])([A-Z])/g, "$1-$2")
    .replace(/([a-zA-Z])([0-9])/g, "$1-$2")
    .toLowerCase();
}

function wrap(name: string, Lc: LucideIcon, opts: Options = {}, source = lucideName(Lc)) {
  const fill = opts.fill ? { fill: opts.fill } : null;
  const C = ({ size = 20, strokeWidth = opts.strokeWidth ?? STROKE, ...rest }: IconProps) => (
    <Lc size={size} strokeWidth={strokeWidth} aria-hidden focusable="false" data-icon={name} {...fill} {...rest} />
  );
  const src: IconSource = opts.composed ? { lucide: source, composed: opts.composed } : { lucide: source };
  return Object.assign(C, { displayName: name, source: src });
}

/** Ícone direto do lucide. */
const icon = (name: string, Lc: LucideIcon, opts?: Omit<Options, "composed">) => wrap(name, Lc, opts);

type El = [IconNode[number][0], Record<string, string>];
const p = (d: string, extra: Record<string, string> = {}): El => ["path", { d, ...extra }];
const c = (cx: number, cy: number, r: number, extra: Record<string, string> = {}): El => [
  "circle",
  { cx: String(cx), cy: String(cy), r: String(r), ...extra },
];
const rect = (x: number, y: number, w: number, h: number, rx: number, extra: Record<string, string> = {}): El => [
  "rect",
  { x: String(x), y: String(y), width: String(w), height: String(h), rx: String(rx), ...extra },
];

/**
 * Ícone composto no estilo lucide. `base` = ícone lucide de onde vêm as peças
 * (registrado como origem); `why` = descrição curta da composição.
 */
function composed(name: string, base: string, why: string, els: El[], opts: Omit<Options, "composed"> = {}) {
  const node: IconNode = els.map(([tag, attrs], i) => [tag, { ...attrs, key: `${name}-${i}` }]);
  return wrap(name, createLucideIcon(`fz-${name}`, node), { ...opts, composed: why }, base);
}

// Peças de ícones lucide reaproveitadas nas composições (caminhos copiados do 0.544).
const LU_MESSAGE_SQUARE =
  "M22 17a2 2 0 0 1-2 2H6.828a2 2 0 0 0-1.414.586l-2.202 2.202A.71.71 0 0 1 2 21.286V5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2z";
const LU_CIRCLE_DASHED = [
  "M10.1 2.182a10 10 0 0 1 3.8 0",
  "M13.9 21.818a10 10 0 0 1-3.8 0",
  "M17.609 3.721a10 10 0 0 1 2.69 2.7",
  "M2.182 13.9a10 10 0 0 1 0-3.8",
  "M20.279 17.609a10 10 0 0 1-2.7 2.69",
  "M21.818 10.1a10 10 0 0 1 0 3.8",
  "M3.721 6.391a10 10 0 0 1 2.7-2.69",
  "M6.391 20.279a10 10 0 0 1-2.69-2.7",
];
const LU_SQUIRCLE = "M12 3c7.2 0 9 1.8 9 9s-1.8 9-9 9-9-1.8-9-9 1.8-9 9-9";
/** "1" de visualização única, centrado na grade. */
const ONE = "m10 9 2.5-2v10";

// ---------------------------------------------------------------------------
// Barra de título
export const IconWindowMinimize = icon("WindowMinimize", L.Minus);
export const IconWindowMaximize = icon("WindowMaximize", L.Square);
export const IconWindowRestore = icon("WindowRestore", L.Copy);
export const IconWindowClose = icon("WindowClose", L.X);

// ---------------------------------------------------------------------------
// Navegação e ações gerais
export const IconSearch = icon("Search", L.Search);
export const IconMenu = icon("Menu", L.EllipsisVertical);
export const IconMoreHorizontal = icon("MoreHorizontal", L.Ellipsis);
export const IconNewChat = icon("NewChat", L.MessageSquarePlus);
export const IconFilterUnread = icon("FilterUnread", L.ListFilter);
export const IconBack = icon("Back", L.ArrowLeft);
export const IconClose = icon("Close", L.X);
export const IconChevronDown = icon("ChevronDown", L.ChevronDown);
export const IconChevronUp = icon("ChevronUp", L.ChevronUp);
export const IconChevronLeft = icon("ChevronLeft", L.ChevronLeft);
export const IconChevronRight = icon("ChevronRight", L.ChevronRight);
export const IconScrollDown = icon("ScrollDown", L.ArrowDownToLine);
export const IconSettings = icon("Settings", L.Settings);
export const IconLogout = icon("Logout", L.LogOut);
/** Sair do grupo / comunidade: mesmo gesto de "sair". */
export const IconLeaveGroup = IconLogout;
export const IconThemeLight = icon("ThemeLight", L.Sun);
export const IconThemeDark = icon("ThemeDark", L.Moon);
export const IconThemeSystem = icon("ThemeSystem", L.SunMoon);
export const IconInfo = icon("Info", L.Info);
export const IconHelp = icon("Help", L.CircleQuestionMark);
export const IconWarning = icon("Warning", L.TriangleAlert);
export const IconRefresh = icon("Refresh", L.RefreshCw);
export const IconExternal = icon("External", L.ExternalLink);
export const IconLinkedDevice = icon("LinkedDevice", L.Laptop);
/** Celular (aparelho principal da conta). */
export const IconPhoneDevice = icon("PhoneDevice", L.Smartphone);
export const IconQrCode = icon("QrCode", L.QrCode);
export const IconLock = icon("Lock", L.Lock);
export const IconKey = icon("Key", L.KeyRound);
export const IconLink = icon("Link", L.Link);
export const IconMention = icon("Mention", L.AtSign);
export const IconAdd = icon("Add", L.Plus);
export const IconCheck = icon("Check", L.Check);
export const IconCheckCircle = icon("CheckCircle", L.CircleCheck);
export const IconSelect = icon("Select", L.SquareCheck);
export const IconUpload = icon("Upload", L.Upload);
export const IconDownload = icon("Download", L.Download);
export const IconGlobe = icon("Globe", L.Globe);
export const IconKeyboard = icon("Keyboard", L.Keyboard);
export const IconStorage = icon("Storage", L.Database);
export const IconPalette = icon("Palette", L.Palette);
export const IconCloudOff = icon("CloudOff", L.CloudOff);
export const IconSparkles = icon("Sparkles", L.Sparkles);
/** "Mostrar na pasta". */
export const IconFolder = icon("Folder", L.FolderOpen);
/** Fundo da conversa. */
export const IconWallpaper = icon("Wallpaper", L.Wallpaper);
// composto: squircle do lucide com o raio (zap) reduzido dentro — remete à marca.
/** Ícone do programa (seletor nas configurações). */
export const IconAppIcon = composed("AppIcon", "squircle", "squircle + raio (zap) reduzido", [
  p(LU_SQUIRCLE),
  p("M13 6.5 8.5 13H12l-1 4.5 4.5-6.5H12z"),
]);
/** Importar imagem (fundo, ícone personalizado). */
export const IconImagePlus = icon("ImagePlus", L.ImagePlus);
export const IconSliders = icon("Sliders", L.SlidersHorizontal);
/** Cor (de destaque, da bolha…). */
export const IconDroplet = icon("Droplet", L.Droplet);
// composto: o lucide não tem "desfoque"; grade de pontos que encolhem para fora.
export const IconBlur = composed("Blur", "circle", "grade de pontos decrescentes (desfoque)", [
  c(12, 12, 2.5),
  c(12, 6, 1),
  c(18, 12, 1),
  c(12, 18, 1),
  c(6, 12, 1),
  p("M6 6h.01M18 6h.01M6 18h.01M18 18h.01M12 2.5h.01M21.5 12h.01M12 21.5h.01M2.5 12h.01"),
]);
export const IconContrast = icon("Contrast", L.Contrast);
/** Restaurar o padrão. */
export const IconReset = icon("Reset", L.RotateCcw);

// ---------------------------------------------------------------------------
// Navegação principal (abas da barra lateral)
export const IconChats = icon("Chats", L.MessageSquareText);
/** Status: anel tracejado com o ponto central (atualizações de contatos). */
export const IconStatus = icon("Status", L.CircleDotDashed);
// composto: ponto cheio no canto (como o `dot` do lucide, maior), para sobrepor.
/** Ponto de "status não visto", para sobrepor ao avatar ou ao ícone de Status. */
export const IconStatusUnreadDot = composed("StatusUnreadDot", "dot", "ponto cheio no canto superior direito", [
  c(18.5, 5.5, 3.5, { fill: "currentColor", stroke: "none" }),
]);
// composto: três pessoas simétricas no traço do `users` do lucide.
export const IconCommunities = composed("Communities", "users", "users simétrico, três pessoas", [
  c(12, 7, 3),
  p("M7 20v-1a4 4 0 0 1 4-4h2a4 4 0 0 1 4 4v1"),
  c(5, 10, 2),
  p("M2 20v-1a3 3 0 0 1 3-3"),
  c(19, 10, 2),
  p("M22 20v-1a3 3 0 0 0-3-3"),
]);
export const IconChannel = icon("Channel", L.Megaphone);
/** Alias no plural, como na aba do app. */
export const IconChannels = IconChannel;

// ---------------------------------------------------------------------------
// Lista de conversas
export const IconArchive = icon("Archive", L.Archive);
export const IconUnarchive = icon("Unarchive", L.ArchiveRestore);
export const IconPin = icon("Pin", L.Pin);
export const IconUnpin = icon("Unpin", L.PinOff);
export const IconMuted = icon("Muted", L.VolumeX);
export const IconUnmuted = icon("Unmuted", L.Volume2);
export const IconNotifications = icon("Notifications", L.Bell);
export const IconNotificationsOff = icon("NotificationsOff", L.BellOff);
export const IconUser = icon("User", L.User);
export const IconAvatarPlaceholder = icon("AvatarPlaceholder", L.CircleUserRound);
export const IconGroup = icon("Group", L.Users);
// composto: `users` do lucide com o "+" no lugar do segundo corpo.
export const IconNewGroup = composed("NewGroup", "users", "users + sinal de mais", [
  c(9, 7, 4),
  p("M2 21v-2a4 4 0 0 1 4-4h5"),
  p("M16 3.128a4 4 0 0 1 0 7.744"),
  p("M18 15v6M15 18h6"),
]);
export const IconAddContact = icon("AddContact", L.UserPlus);
export const IconBlocked = icon("Blocked", L.Ban);
/** Marcar como não lida: balão com o ponto de não lida. */
export const IconMarkUnread = icon("MarkUnread", L.MessageSquareDot);
// composto: `message-square` do lucide com um ✓ dentro (não existe message-square-check).
/** Marcar como lida. */
export const IconMarkRead = composed("MarkRead", "message-square", "message-square + check", [
  p(LU_MESSAGE_SQUARE),
  p("m8.5 11 2.5 2.5 4.5-4.5"),
]);
export const IconLabel = icon("Label", L.Tag);
/** Alias: a tela de "Etiquetas" usa o mesmo desenho. */
export const IconLabels = IconLabel;
export const IconBusiness = icon("Business", L.Store);
export const IconVerified = icon("Verified", L.BadgeCheck);
export const IconClearChat = icon("ClearChat", L.BrushCleaning);

// ---------------------------------------------------------------------------
// Chamadas
export const IconCall = icon("Call", L.Phone);
export const IconVideoCall = icon("VideoCall", L.Video);
export const IconIncomingCall = icon("IncomingCall", L.PhoneIncoming);
export const IconOutgoingCall = icon("OutgoingCall", L.PhoneOutgoing);
export const IconMissedCall = icon("MissedCall", L.PhoneMissed);
export const IconEndCall = icon("EndCall", L.PhoneOff);
export const IconMicOff = icon("MicOff", L.MicOff);
export const IconVideoOff = icon("VideoOff", L.VideoOff);
export const IconScreenShare = icon("ScreenShare", L.ScreenShare);

// ---------------------------------------------------------------------------
// Mensagens: status de entrega (traço 2.25, para 14–16 px)
export const IconStatusPending = icon("StatusPending", L.Clock, { strokeWidth: STATUS_STROKE });
export const IconStatusSent = icon("StatusSent", L.Check, { strokeWidth: STATUS_STROKE });
export const IconStatusDelivered = icon("StatusDelivered", L.CheckCheck, { strokeWidth: STATUS_STROKE });
/** Mesmo desenho do entregue; a cor de "lida" vem do tema. */
export const IconStatusRead = icon("StatusRead", L.CheckCheck, { strokeWidth: STATUS_STROKE });
export const IconStatusFailed = icon("StatusFailed", L.CircleAlert, { strokeWidth: STATUS_STROKE });

// Mensagens: ações e marcadores
export const IconReply = icon("Reply", L.Reply);
export const IconForward = icon("Forward", L.Forward);
/** Marcador "Encaminhada" acima do texto da mensagem (pequeno, em linha). */
export const IconForwarded = icon("Forwarded", L.Forward);
// composto: `reply-all` do lucide espelhado (seta dupla para a direita).
/** Marcador "Encaminhada com frequência". */
export const IconForwardedMany = composed("ForwardedMany", "reply-all", "reply-all espelhado", [
  p("m12 17 5-5-5-5"),
  p("M2 18v-2a4 4 0 0 1 4-4h11"),
  p("m17 17 5-5-5-5"),
]);
export const IconCopy = icon("Copy", L.Copy);
export const IconShare = icon("Share", L.Share);
export const IconHeart = icon("Heart", L.Heart);
export const IconHeartOff = icon("HeartOff", L.HeartOff);
export const IconReport = icon("Report", L.ThumbsDown);
export const IconEdit = icon("Edit", L.Pencil);
/** Rascunho na lista de conversas. */
export const IconDraft = IconEdit;
export const IconDelete = icon("Delete", L.Trash2);
export const IconStar = icon("Star", L.Star);
export const IconBookmark = icon("Bookmark", L.Bookmark);
export const IconBookmarkFilled = icon("BookmarkFilled", L.Bookmark, { fill: "currentColor" });
export const IconStarFilled = icon("StarFilled", L.Star, { fill: "currentColor" });
/** Mensagens favoritas (tela "Mensagens favoritas"). */
export const IconStarred = IconStar;
/** Mensagem apagada. Diagonal invertida em relação ao Bloqueado (`ban`). */
export const IconRevoked = icon("Revoked", L.CircleSlash2);
export const IconReaction = icon("Reaction", L.SmilePlus);
// composto: círculo do lucide com o "1" de visualização única.
/** Ver uma vez (mídia de visualização única, ainda não aberta). */
export const IconViewOnce = composed("ViewOnce", "circle", "círculo + algarismo 1", [c(12, 12, 10), p(ONE)]);
// composto: `circle-dashed` do lucide com o "1" (o anel se desfaz depois de aberto).
/** Ver uma vez, já aberta. */
export const IconViewOnceOpened = composed(
  "ViewOnceOpened",
  "circle-dashed",
  "circle-dashed + algarismo 1",
  [...LU_CIRCLE_DASHED.map((d) => p(d)), p(ONE)],
);
/** Mensagens temporárias (relógio que se apaga). */
export const IconDisappearing = icon("Disappearing", L.ClockFading);
// composto: seta do `reply` do lucide + pessoa (`user` reduzido).
/** Responder em particular (no grupo). */
export const IconReplyPrivately = composed("ReplyPrivately", "reply", "reply + user", [
  p("m7 17-4-4 4-4"),
  p("M3 13h8"),
  c(16.5, 8, 3),
  p("M12 20.5a4.5 4.5 0 0 1 9 0"),
]);

// Formatação de texto (barra do compositor)
export const IconBold = icon("Bold", L.Bold);
export const IconItalic = icon("Italic", L.Italic);
export const IconStrikethrough = icon("Strikethrough", L.Strikethrough);
export const IconCode = icon("Code", L.CodeXml);

// ---------------------------------------------------------------------------
// Mídia
export const IconImage = icon("Image", L.Image);
/** Galeria: "Mídia, links e docs". */
export const IconMedia = icon("Media", L.Images);
/** Mídia de vídeo; mesmo desenho da chamada de vídeo. */
export const IconVideo = IconVideoCall;
export const IconCamera = icon("Camera", L.Camera);
export const IconDocument = icon("Document", L.FileText);
export const IconAudio = icon("Audio", L.Headphones);
/** Mensagem de voz (lista de conversas e cabeçalho do player). */
export const IconVoiceNote = icon("VoiceNote", L.Mic);
export const IconSticker = icon("Sticker", L.Sticker);
// composto: `rectangle-horizontal` do lucide com as letras G I F no traço do conjunto.
export const IconGif = composed("Gif", "rectangle-horizontal", "rectangle-horizontal + letras GIF", [
  rect(2, 6, 20, 12, 2),
  p("M9.5 10.25A1.75 1.75 0 0 0 8 9.5h-.5A1.5 1.5 0 0 0 6 11v2a1.5 1.5 0 0 0 1.5 1.5H8a1.5 1.5 0 0 0 1.5-1.5v-.75H8"),
  p("M12 9.5v5"),
  p("M15 14.5v-5h3M15 12h2.25"),
]);
export const IconPoll = icon("Poll", L.ChartBarBig);
export const IconEvent = icon("Event", L.CalendarDays);
export const IconLocation = icon("Location", L.MapPin);
// composto: `map-pin` do lucide a 75% + duas ondas como as do `radio`.
export const IconLiveLocation = composed("LiveLocation", "map-pin", "map-pin reduzido + ondas", [
  p("M15 10c0 3.745-4.154 7.645-5.549 8.849a.75.75 0 0 1-.902 0C7.154 17.645 3 13.745 3 10a6 6 0 0 1 12 0"),
  c(9, 10, 2.25),
  p("M17.96 5.125a8.5 8.5 0 0 1 0 9.75"),
  p("M20.8 3.12a12 12 0 0 1 0 13.76"),
]);
export const IconContactCard = icon("ContactCard", L.Contact);
// composto: `rectangle-horizontal` do lucide com as letras H D.
export const IconHd = composed("Hd", "rectangle-horizontal", "rectangle-horizontal + letras HD", [
  rect(2, 6, 20, 12, 2),
  p("M6.5 9.5v5M10 9.5v5M6.5 12H10"),
  p("M13.5 9.5v5H15a2.5 2.5 0 0 0 0-5z"),
]);
export const IconPlay = icon("Play", L.Play, { fill: "currentColor" });
export const IconPlayCircle = icon("PlayCircle", L.CirclePlay);
export const IconPause = icon("Pause", L.Pause, { fill: "currentColor" });

// ---------------------------------------------------------------------------
// Compositor
export const IconEmoji = icon("Emoji", L.Smile);
export const IconAttach = icon("Attach", L.Paperclip);
export const IconMic = icon("Mic", L.Mic);
export const IconSend = icon("Send", L.SendHorizontal);
// composto: `square` do lucide reduzido a 12 e cheio (botão de parar gravação).
export const IconStopRecording = composed("StopRecording", "square", "square reduzido e cheio", [
  rect(6, 6, 12, 12, 2, { fill: "currentColor" }),
]);

// ---------------------------------------------------------------------------
// Seletor de emoji (abas de categoria)
export const IconEmojiRecent = icon("EmojiRecent", L.History);
export const IconEmojiSmileys = IconEmoji;
export const IconEmojiAnimals = icon("EmojiAnimals", L.PawPrint);
export const IconEmojiFood = icon("EmojiFood", L.Coffee);
export const IconEmojiActivity = icon("EmojiActivity", L.Volleyball);
export const IconEmojiTravel = icon("EmojiTravel", L.Car);
export const IconEmojiObjects = icon("EmojiObjects", L.Lightbulb);
export const IconEmojiSymbols = icon("EmojiSymbols", L.Heart);
export const IconEmojiFlags = icon("EmojiFlags", L.Flag);

// ---------------------------------------------------------------------------
// Rabicho da bolha de mensagem.
// composto: forma cheia (o lucide não tem rabicho de balão; aqui o preenchimento é a
// própria função — ele continua o fundo da bolha). Base reta, ponta arredondada.
export interface BubbleTailProps extends Omit<SVGProps<SVGSVGElement>, "ref"> {
  /** "right" = mensagem enviada (bolha à direita); "left" = recebida. */
  side?: "left" | "right";
  /** Altura em px (padrão 13); a largura acompanha a proporção 9:13. */
  size?: number;
}

/**
 * Rabicho da bolha. Pinte com `color` (usa `currentColor`) igual ao fundo da bolha
 * e posicione colado no canto superior: lado direito em `right: -9px; top: 0`,
 * lado esquerdo em `left: -9px; top: 0` (com o canto superior correspondente da
 * bolha sem arredondamento).
 */
export function BubbleTail({ side = "right", size = 13, style, ...rest }: BubbleTailProps) {
  const w = (size * 9) / 13;
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 9 13"
      width={w}
      height={size}
      aria-hidden
      focusable="false"
      data-icon="BubbleTail"
      style={{ display: "block", transform: side === "left" ? "scaleX(-1)" : undefined, ...style }}
      {...rest}
    >
      {/* base reta encostada na bolha (x=0), ponta arredondada no alto, curva côncava descendo */}
      <path d="M0 0h7.4a1.3 1.3 0 0 1 1.02 2.1C6.3 4.8 3.6 8.6 0 13z" fill="currentColor" />
    </svg>
  );
}

// ---------------------------------------------------------------------------
// Marca do EmberZap (Emblema Z, engrenagem laranja com Z): 256 px e uma cópia de 64 px para
// os tamanhos pequenos (o navegador reduz melhor a partir dela).
export const APP_LOGO_URL: string = appLogoUrl;
/** Para 16–32 px. */
export const APP_LOGO_SMALL_URL: string = appLogoSmallUrl;

/**
 * Prévias das variantes do ícone do programa (seletor nas configurações). "default" é o
 * Emblema Z (PNG); as outras têm mestre em ./app/variants/<id>.svg, gerados com os PNG de
 * src-tauri/icons/variants/ por `node ui/src/icons/app/build-app-icons.mjs --variants`.
 */
export const APP_ICON_PREVIEWS: Record<Exclude<AppIconId, "custom">, string> = {
  default: appIconDefault,
  classic: appIconClassic,
  graphite: appIconGraphite,
  light: appIconLight,
  ocean: appIconOcean,
  sunset: appIconSunset,
  mono: appIconMono,
};

export interface AppLogoProps extends Omit<React.ImgHTMLAttributes<HTMLImageElement>, "src"> {
  size?: number;
}

export function AppLogo({ size = 64, alt = "EmberZap", ...rest }: AppLogoProps) {
  return <img src={size <= 32 ? appLogoSmallUrl : appLogoUrl} width={size} height={size} alt={alt} draggable={false} {...rest} />;
}
