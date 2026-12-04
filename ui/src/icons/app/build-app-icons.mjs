// Gera os ícones do app ferrozap (PNG + ICO), os da bandeja e as variantes de cor do
// ícone do programa a partir dos SVG mestres.
// Sem dependências: rasteriza com o Edge/Chrome headless (fundo transparente), recorta
// o PNG com um decodificador mínimo (zlib do Node) e monta o .ico com entradas PNG.
//
//   node ui/src/icons/app/build-app-icons.mjs [pasta-de-saída]   tudo
//   node ui/src/icons/app/build-app-icons.mjs --variants         só as variantes
//
// Saída padrão: src-tauri/icons/ se a pasta existir; senão, esta mesma pasta.
// Variantes: SVG mestres em ./variants/<id>.svg (gerados da tabela VARIANTS abaixo) e
// PNG em <saída>/variants/<id>.png (256) e <id>-32.png (32, geometria "small").
// O modo --variants não toca em mais nada (ícones do exe/instalador e bandeja ficam).
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import zlib from "node:zlib";

const here = dirname(fileURLToPath(import.meta.url));
const repo = resolve(here, "../../../..");
const tauriIcons = join(repo, "src-tauri", "icons");
const args = process.argv.slice(2);
const variantsOnly = args.includes("--variants");
const outArg = args.find((a) => !a.startsWith("--"));
const outDir = outArg ? resolve(outArg) : existsSync(tauriIcons) ? tauriIcons : here;
mkdirSync(outDir, { recursive: true });

// ---------------------------------------------------------------------------
// Variantes do ícone do programa. Mesma identidade (placa + balão com rabicho à direita
// + raio); muda só a paleta. IDs fixos no contrato (ui/src/lib/types.ts, AppIconId).
//   tile   = degradê da placa (alto-esquerda → baixo-direita)
//   rim    = filete interno da placa [cor, opacidade]
//   bubble = degradê do balão;  bolt = degradê do raio;  shadow = opacidade da sombra
// "default" (o Emblema Z do EmberZap) não sai daqui: é PNG desenhado à parte, em
// src-tauri/icons/emberzap-1024.png, como os ícones do exe/instalador.
const VARIANTS = {
  classic: { label: "Clássico", tile: ["#25404a", "#0b161b"], rim: ["#ffffff", 0.07], bubble: ["#3ddbb5", "#00a884"], bolt: ["#ffe17a", "#ffbe2e"], shadow: 0.28 },
  graphite: { label: "Grafite", tile: ["#3b4046", "#121416"], rim: ["#ffffff", 0.08], bubble: ["#e4e8eb", "#a9b1b8"], bolt: ["#3d4349", "#1a1d20"], shadow: 0.34 },
  light: { label: "Claro", tile: ["#ffffff", "#e3e9ec"], rim: ["#0b161b", 0.1], bubble: ["#3ddbb5", "#00a884"], bolt: ["#ffe17a", "#ffb81f"], shadow: 0.13 },
  ocean: { label: "Oceano", tile: ["#13507c", "#061a2e"], rim: ["#ffffff", 0.08], bubble: ["#72d6ff", "#1d74dc"], bolt: ["#ffffff", "#c4ecff"], shadow: 0.3 },
  sunset: { label: "Pôr do sol", tile: ["#5c2150", "#1f0a1d"], rim: ["#ffffff", 0.08], bubble: ["#ffb35c", "#ff4f80"], bolt: ["#fff7cf", "#ffd25e"], shadow: 0.3 },
  mono: { label: "Mono", tile: ["#000000", "#000000"], rim: ["#ffffff", 0], bubble: ["#ffffff", "#ffffff"], bolt: ["#000000", "#000000"], shadow: 0 },
};

// Geometria igual à de ferrozap.svg (big) e ferrozap-small.svg (small, 16–32 px).
const GEOM = {
  big: {
    tile: `<rect x="48" y="48" width="928" height="928" rx="216" fill="url(#t)"/>`,
    rim: (c, o) => `<rect x="50" y="50" width="924" height="924" rx="214" fill="none" stroke="${c}" stroke-opacity="${o}" stroke-width="4"/>`,
    bubble: "M384 264H640A168 168 0 0 1 808 432V572C808 652 818 728 858 800C772 794 706 758 662 704H384A168 168 0 0 1 216 536V432A168 168 0 0 1 384 264Z",
    shadowDy: 22,
    bolt: "M566 318L404 516H502L462 664L628 446H526Z",
    boltStroke: 30,
  },
  small: {
    tile: `<rect x="16" y="16" width="992" height="992" rx="232" fill="url(#t)"/>`,
    rim: (c, o) => `<rect x="18" y="18" width="988" height="988" rx="230" fill="none" stroke="${c}" stroke-opacity="${o}" stroke-width="6"/>`,
    bubble: "M340 190H684A190 190 0 0 1 874 380V600C874 690 884 790 936 880C836 874 760 836 712 772H340A190 190 0 0 1 150 582V380A190 190 0 0 1 340 190Z",
    shadowDy: 0,
    bolt: "M577 256L366 513H494L442 706L658 423H525Z",
    boltStroke: 44,
  },
};

function variantSvg(id, v, size) {
  const g = GEOM[size];
  const grad = (name, [a, b], x1, y1, x2, y2) =>
    `<linearGradient id="${name}" x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}"><stop offset="0" stop-color="${a}"/><stop offset="1" stop-color="${b}"/></linearGradient>`;
  const parts = [
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">`,
    `  <!-- ferrozap · variante "${id}" (${v.label})${size === "small" ? ", geometria para 16–32 px" : ""}.`,
    `       Gerado por build-app-icons.mjs a partir da tabela VARIANTS; edite a paleta lá. -->`,
    `  <defs>${grad("t", v.tile, 0, 0, 1, 1)}${grad("b", v.bubble, 0.15, 0, 0.85, 1)}${grad("z", v.bolt, 0, 0, 0, 1)}</defs>`,
    `  ${g.tile}`,
  ];
  if (v.rim[1] > 0) parts.push(`  ${g.rim(v.rim[0], v.rim[1])}`);
  if (v.shadow > 0 && g.shadowDy)
    parts.push(`  <path d="${g.bubble}" fill="#000000" fill-opacity="${v.shadow}" transform="translate(0 ${g.shadowDy})"/>`);
  parts.push(`  <path d="${g.bubble}" fill="url(#b)"/>`);
  parts.push(`  <path d="${g.bolt}" fill="url(#z)" stroke="url(#z)" stroke-width="${g.boltStroke}" stroke-linejoin="round"/>`);
  parts.push(`</svg>`, "");
  return parts.join("\n");
}

const variantDir = join(here, "variants");
mkdirSync(variantDir, { recursive: true });
const variantSources = {};
for (const [id, v] of Object.entries(VARIANTS)) {
  const big = variantSvg(id, v, "big");
  writeFileSync(join(variantDir, `${id}.svg`), big); // mestre (prévia no seletor)
  variantSources[id] = { big, small: variantSvg(id, v, "small") };
}

// ---------------------------------------------------------------------------
// SVGs da bandeja (32×32): balão do ferrozap chapado, raio vazado; variante com ponto.
const TRAY_BUBBLE =
  "M9 4H23a7 7 0 0 1 7 7v5c0 3 .3 6 1.3 9.5-3.3-.3-5.7-1.7-7.3-3.5H9a7 7 0 0 1-7-7V11a7 7 0 0 1 7-7z";
const TRAY_BOLT = "M18 6.2L11.2 14.6H15.2L13.8 20.6L20.8 11.8H16.8Z";
function traySvg(color, unread) {
  const dot = unread
    ? `<circle cx="25.5" cy="6.5" r="7" fill="#000"/>`
    : "";
  const badge = unread ? `<circle cx="25.5" cy="6.5" r="5" fill="#f15c6d"/>` : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">
  <defs><mask id="m" maskUnits="userSpaceOnUse" x="0" y="0" width="32" height="32">
    <rect width="32" height="32" fill="#fff"/>
    <path d="${TRAY_BOLT}" fill="#000" stroke="#000" stroke-width="1.2" stroke-linejoin="round"/>${dot}
  </mask></defs>
  <path d="${TRAY_BUBBLE}" fill="${color}" mask="url(#m)"/>${badge}
</svg>
`;
}
const traySources = {
  "tray-light": traySvg("#ffffff", false), // para barra de tarefas escura
  "tray-light-unread": traySvg("#ffffff", true),
  "tray-dark": traySvg("#1b1f22", false), // para barra de tarefas clara
  "tray-dark-unread": traySvg("#1b1f22", true),
};

const appSvg = readFileSync(join(here, "ferrozap.svg"), "utf8");
// variante simplificada (placa sem margem, raio maior) para 16–32 px
const appSmallSvg = readFileSync(join(here, "ferrozap-small.svg"), "utf8");

if (!variantsOnly) {
  // os SVG da bandeja ficam sempre aqui também (a galeria os importa)
  for (const [name, svg] of Object.entries(traySources)) {
    writeFileSync(join(here, `${name}.svg`), svg);
    if (outDir !== here) writeFileSync(join(outDir, `${name}.svg`), svg);
  }
  if (outDir !== here) {
    writeFileSync(join(outDir, "ferrozap.svg"), appSvg);
    writeFileSync(join(outDir, "ferrozap-small.svg"), appSmallSvg);
  }
}

// ---------------------------------------------------------------------------
// O que rasterizar
const APP_SIZES = [1024, 512, 256, 128, 64, 48, 40, 32, 24, 20, 16];
const TRAY_SIZES = [48, 40, 32, 24, 20, 16];
const jobs = [];
if (!variantsOnly) {
  for (const s of APP_SIZES) jobs.push({ key: `app-${s}`, svg: s <= 32 ? appSmallSvg : appSvg, size: s });
  for (const [name, svg] of Object.entries(traySources))
    for (const s of TRAY_SIZES) jobs.push({ key: `${name}-${s}`, svg, size: s });
}
for (const [id, src] of Object.entries(variantSources)) {
  jobs.push({ key: `variant-${id}-256`, svg: src.big, size: 256 });
  jobs.push({ key: `variant-${id}-32`, svg: src.small, size: 32 });
}

// layout em fluxo
const PAGE_W = 1100;
let x = 0, y = 0, rowH = 0;
for (const j of jobs) {
  if (x + j.size > PAGE_W) { x = 0; y += rowH + 8; rowH = 0; }
  j.x = x; j.y = y; x += j.size + 8; rowH = Math.max(rowH, j.size);
}
const PAGE_H = y + rowH + 8;
const html = `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;background:transparent;overflow:hidden}
img{position:absolute;display:block}
</style></head><body>${jobs
  .map((j) => `<img style="left:${j.x}px;top:${j.y}px" width="${j.size}" height="${j.size}" src="data:image/svg+xml;base64,${Buffer.from(j.svg).toString("base64")}">`)
  .join("")}</body></html>`;

const tmp = mkdtempSync(join(tmpdir(), "fz-icons-"));
const page = join(tmp, "sprite.html");
const shot = join(tmp, "sprite.png");
writeFileSync(page, html);

const browsers = [
  process.env.FZ_BROWSER,
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
  "/usr/bin/chromium",
  "/usr/bin/google-chrome",
].filter(Boolean);
const browser = browsers.find((b) => existsSync(b));
if (!browser) throw new Error("Edge/Chrome não encontrado; defina FZ_BROWSER");
execFileSync(browser, [
  "--headless=new",
  "--disable-gpu",
  "--hide-scrollbars",
  "--force-device-scale-factor=1",
  "--default-background-color=00000000",
  `--user-data-dir=${join(tmp, "profile")}`,
  `--window-size=${PAGE_W},${PAGE_H}`,
  `--screenshot=${shot}`,
  pathToFileURL(page).href,
], { stdio: "ignore" });

// ---------------------------------------------------------------------------
// PNG mínimo (8 bits, RGB/RGBA, sem entrelaçamento)
function decodePng(buf) {
  let p = 8, w = 0, h = 0, ct = 0;
  const idat = [];
  while (p < buf.length) {
    const len = buf.readUInt32BE(p), type = buf.toString("ascii", p + 4, p + 8);
    const data = buf.subarray(p + 8, p + 8 + len);
    if (type === "IHDR") {
      w = data.readUInt32BE(0); h = data.readUInt32BE(4); ct = data[9];
      if (data[8] !== 8 || data[12] !== 0 || (ct !== 6 && ct !== 2)) throw new Error("PNG não suportado");
    } else if (type === "IDAT") idat.push(data);
    p += 12 + len;
  }
  const bpp = ct === 6 ? 4 : 3, stride = w * bpp;
  const raw = zlib.inflateSync(Buffer.concat(idat));
  const px = Buffer.alloc(w * h * 4);
  let prev = Buffer.alloc(stride), cur = Buffer.alloc(stride);
  for (let r = 0; r < h; r++) {
    const f = raw[r * (stride + 1)];
    raw.copy(cur, 0, r * (stride + 1) + 1, (r + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? cur[i - bpp] : 0, b = prev[i], c = i >= bpp ? prev[i - bpp] : 0;
      let v = cur[i];
      if (f === 1) v += a;
      else if (f === 2) v += b;
      else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) { const pp = a + b - c, pa = Math.abs(pp - a), pb = Math.abs(pp - b), pc = Math.abs(pp - c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      cur[i] = v & 255;
    }
    for (let i = 0; i < w; i++) {
      const o = (r * w + i) * 4;
      px[o] = cur[i * bpp]; px[o + 1] = cur[i * bpp + 1]; px[o + 2] = cur[i * bpp + 2]; px[o + 3] = bpp === 4 ? cur[i * bpp + 3] : 255;
    }
    [prev, cur] = [cur, prev];
  }
  return { w, h, px };
}
function chunk(type, data) {
  const len = Buffer.alloc(4); len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4); crc.writeUInt32BE(zlib.crc32(td) >>> 0);
  return Buffer.concat([len, td, crc]);
}
function encodePng(w, h, px) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 6;
  const raw = Buffer.alloc(h * (w * 4 + 1));
  for (let r = 0; r < h; r++) px.copy(raw, r * (w * 4 + 1) + 1, r * w * 4, (r + 1) * w * 4);
  return Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", ihdr),
    chunk("IDAT", zlib.deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}
function crop(img, x0, y0, s) {
  const out = Buffer.alloc(s * s * 4);
  for (let r = 0; r < s; r++) img.px.copy(out, r * s * 4, ((y0 + r) * img.w + x0) * 4, ((y0 + r) * img.w + x0 + s) * 4);
  return encodePng(s, s, out);
}
function ico(entries) {
  const head = Buffer.alloc(6 + 16 * entries.length);
  head.writeUInt16LE(0, 0); head.writeUInt16LE(1, 2); head.writeUInt16LE(entries.length, 4);
  let off = head.length;
  entries.forEach(({ size, png }, i) => {
    const e = 6 + i * 16;
    head[e] = size >= 256 ? 0 : size; head[e + 1] = size >= 256 ? 0 : size;
    head.writeUInt16LE(1, e + 4); head.writeUInt16LE(32, e + 6);
    head.writeUInt32LE(png.length, e + 8); head.writeUInt32LE(off, e + 12);
    off += png.length;
  });
  return Buffer.concat([head, ...entries.map((e) => e.png)]);
}

const sprite = decodePng(readFileSync(shot));
const png = Object.fromEntries(jobs.map((j) => [j.key, crop(sprite, j.x, j.y, j.size)]));
rmSync(tmp, { recursive: true, force: true });

const written = [];
const put = (name, data) => {
  mkdirSync(dirname(join(outDir, name)), { recursive: true });
  writeFileSync(join(outDir, name), data);
  written.push(name);
};
if (!variantsOnly) {
  for (const s of [32, 128, 256, 512, 1024]) put(`ferrozap-${s}.png`, png[`app-${s}`]);
  put("ferrozap.ico", ico([16, 20, 24, 32, 40, 48, 64, 128, 256].map((s) => ({ size: s, png: png[`app-${s}`] }))));
  for (const name of Object.keys(traySources)) {
    for (const s of [16, 32]) put(`${name}-${s}.png`, png[`${name}-${s}`]);
    put(`${name}.ico`, ico([16, 20, 24, 32, 40, 48].map((s) => ({ size: s, png: png[`${name}-${s}`] }))));
  }
}
// variantes (janela e bandeja; o backend embute com include_bytes!)
for (const id of Object.keys(variantSources)) {
  put(`variants/${id}.png`, png[`variant-${id}-256`]);
  put(`variants/${id}-32.png`, png[`variant-${id}-32`]);
}
// Os ícones do exe/instalador (icon.ico, 32x32.png, 128x128*.png, Square*Logo, StoreLogo,
// brand-*.png) são o Emblema Z e saem de src-tauri/icons/emberzap-1024.png, não daqui.
console.log(`ícones em ${outDir}:\n  ${written.join("\n  ")}`);
