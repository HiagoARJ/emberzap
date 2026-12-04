// Imagens fictícias dos simuladores (SVG em data URL, geradas aqui; nada externo).
import { hashString } from "@/lib/format";

export function svgUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

const SKIN = ["#f1c7a5", "#e0a77f", "#c68654", "#8d5a3b", "#5c3a24", "#f5d6c0"];
const HAIR = ["#2b1d14", "#4a2f1d", "#7a4b2a", "#c49a5b", "#1b1b1b", "#8a3b2a", "#b5b5b5"];
const BG = [
  ["#7f9cf5", "#5a67d8"],
  ["#f6ad55", "#dd6b20"],
  ["#68d391", "#2f855a"],
  ["#f687b3", "#b83280"],
  ["#63b3ed", "#2b6cb0"],
  ["#b794f4", "#6b46c1"],
  ["#fbd38d", "#c05621"],
  ["#81e6d9", "#2c7a7b"],
];

const pick = <T>(list: readonly T[], h: number, salt: number): T => list[(h >>> salt) % list.length]!;

/** Retrato estilizado (cabeça + ombros) com cores estáveis pela semente. */
export function avatarArt(seed: string): string {
  const h = hashString(seed);
  const [b1, b2] = pick(BG, h, 0);
  const skin = pick(SKIN, h, 3);
  const hair = pick(HAIR, h, 7);
  const shirt = pick(["#2d3748", "#c53030", "#2b6cb0", "#276749", "#975a16", "#553c9a", "#e2e8f0"], h, 11);
  const long = (h >>> 15) % 2 === 0;
  const hairPath = long
    ? `<path d="M30 52c0-22 14-34 34-34s34 12 34 34v34c-6 4-12 4-16 0V56H46v30c-4 4-10 4-16 0z" fill="${hair}"/>`
    : `<path d="M34 50c0-18 12-28 30-28s30 10 30 28c-6-8-16-12-30-12s-24 4-30 12z" fill="${hair}"/>`;
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${b1}"/><stop offset="1" stop-color="${b2}"/></linearGradient></defs><rect width="128" height="128" fill="url(#g)"/>${long ? hairPath : ""}<path d="M22 128c4-26 22-38 42-38s38 12 42 38z" fill="${shirt}"/><rect x="56" y="74" width="16" height="20" rx="6" fill="${skin}"/><ellipse cx="64" cy="56" rx="22" ry="25" fill="${skin}"/>${long ? `<path d="M42 50c4-14 12-20 22-20s18 6 22 20c-8-4-14-10-22-10s-14 6-22 10z" fill="${hair}"/>` : hairPath}<circle cx="56" cy="58" r="2.4" fill="#2d2d2d"/><circle cx="72" cy="58" r="2.4" fill="#2d2d2d"/><path d="M57 68q7 5 14 0" stroke="#7a3e2e" stroke-width="2.4" fill="none" stroke-linecap="round"/></svg>`,
  );
}

/** Logotipo de canal: forma geométrica e um glifo curto sobre fundo em degradê. */
export function channelLogo(seed: string, glyph: string): string {
  const h = hashString(seed);
  const [b1, b2] = pick(BG, h, 2);
  const shape = (h >>> 9) % 3;
  const deco =
    shape === 0
      ? `<circle cx="96" cy="30" r="26" fill="#fff" opacity=".18"/><circle cx="26" cy="104" r="34" fill="#000" opacity=".12"/>`
      : shape === 1
        ? `<path d="M0 92 128 40v88H0z" fill="#000" opacity=".14"/>`
        : `<rect x="70" y="-20" width="70" height="70" rx="14" transform="rotate(25 105 15)" fill="#fff" opacity=".16"/>`;
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${b1}"/><stop offset="1" stop-color="${b2}"/></linearGradient></defs><rect width="128" height="128" fill="url(#g)"/>${deco}<text x="64" y="80" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="44" font-weight="700" fill="#fff">${glyph}</text></svg>`,
  );
}

export type Scene = "sunset" | "beach" | "city" | "forest" | "coffee" | "flowers" | "stars";

const W = 1080;
const H = 1920;

const SCENES: Record<Scene, string> = {
  sunset: `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#2d1b69"/><stop offset=".45" stop-color="#f06c64"/><stop offset=".7" stop-color="#ffcf7a"/></linearGradient></defs><rect width="${W}" height="${H}" fill="url(#s)"/><circle cx="540" cy="1140" r="170" fill="#fff1c1"/><path d="M0 1250 220 1000 420 1180 640 930 880 1170 1080 1020V1920H0z" fill="#5b2c6f"/><path d="M0 1420 300 1220 560 1380 820 1200 1080 1340V1920H0z" fill="#3a1d4f"/><path d="M0 1600 360 1480 700 1580 1080 1470V1920H0z" fill="#22102f"/>`,
  beach: `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5ec8f2"/><stop offset=".5" stop-color="#bfeaff"/></linearGradient></defs><rect width="${W}" height="${H}" fill="url(#s)"/><circle cx="820" cy="380" r="110" fill="#fff6c9"/><rect y="980" width="${W}" height="420" fill="#1aa0c8"/><path d="M0 1060q270 -40 540 0t540 0v30q-270 40 -540 0t-540 0z" fill="#fff" opacity=".5"/><path d="M0 1320q540 -120 1080 0V1920H0z" fill="#f4d9a2"/><path d="M210 1500q-10 -320 90 -560" stroke="#7a4f2a" stroke-width="26" fill="none" stroke-linecap="round"/><path d="M300 940q-150 -30 -230 60q120 -30 230 -60zm0 0q60 -140 200 -150q-100 60 -200 150zm0 0q150 -40 240 50q-130 -20 -240 -50zm0 0q-60 -140 -210 -160q110 70 210 160z" fill="#2f855a"/>`,
  city: `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0b1026"/><stop offset="1" stop-color="#3b2a6b"/></linearGradient></defs><rect width="${W}" height="${H}" fill="url(#s)"/><circle cx="780" cy="360" r="70" fill="#f5f0d8"/><g fill="#141a3a"><rect x="40" y="980" width="180" height="940"/><rect x="240" y="760" width="200" height="1160"/><rect x="460" y="1060" width="150" height="860"/><rect x="630" y="860" width="220" height="1060"/><rect x="870" y="1120" width="180" height="800"/></g><g fill="#ffd66b" opacity=".85"><rect x="280" y="820" width="30" height="40"/><rect x="350" y="900" width="30" height="40"/><rect x="280" y="1040" width="30" height="40"/><rect x="680" y="940" width="30" height="40"/><rect x="760" y="1020" width="30" height="40"/><rect x="90" y="1060" width="30" height="40"/><rect x="920" y="1200" width="30" height="40"/><rect x="510" y="1140" width="30" height="40"/><rect x="760" y="1260" width="30" height="40"/></g>`,
  forest: `<rect width="${W}" height="${H}" fill="#cfe8d5"/><circle cx="300" cy="420" r="120" fill="#fffbe6" opacity=".8"/><g fill="#2f6b4f"><path d="M160 1500 300 900 440 1500z"/><path d="M520 1560 700 760 880 1560z"/><path d="M820 1500 950 1000 1080 1500z"/></g><g fill="#1f4d38"><path d="M0 1700 160 1100 320 1700z"/><path d="M360 1760 540 1000 720 1760z"/><path d="M700 1780 880 1180 1060 1780z"/></g><rect y="1680" width="${W}" height="240" fill="#16382a"/>`,
  coffee: `<rect width="${W}" height="${H}" fill="#e9d8c4"/><rect y="1180" width="${W}" height="740" fill="#8b5e3c"/><ellipse cx="540" cy="1180" rx="330" ry="90" fill="#f7f2ea"/><path d="M300 860h480l-40 330q-200 60 -400 0z" fill="#fdfaf5"/><ellipse cx="540" cy="860" rx="240" ry="56" fill="#6b3f22"/><path d="M500 850q40 -30 80 0q-40 25 -80 0z" fill="#e8c9a4"/><path d="M780 930q120 10 110 110q-10 90 -150 80" stroke="#fdfaf5" stroke-width="34" fill="none"/><path d="M470 720q-40 -80 20 -150M560 700q-40 -90 30 -170" stroke="#fff" stroke-width="16" fill="none" opacity=".6" stroke-linecap="round"/>`,
  flowers: `<rect width="${W}" height="${H}" fill="#fde2e4"/><g stroke="#4a8b55" stroke-width="18"><path d="M300 1900V1100"/><path d="M560 1900V900"/><path d="M800 1900V1180"/></g><g><circle cx="300" cy="1060" r="110" fill="#f48fb1"/><circle cx="300" cy="1060" r="40" fill="#ffd54f"/><circle cx="560" cy="860" r="140" fill="#ce93d8"/><circle cx="560" cy="860" r="50" fill="#fff59d"/><circle cx="800" cy="1140" r="100" fill="#ef9a9a"/><circle cx="800" cy="1140" r="36" fill="#ffe082"/></g>`,
  stars: `<rect width="${W}" height="${H}" fill="#0d1b2a"/><g fill="#fff">${Array.from({ length: 70 }, (_, i) => `<circle cx="${(i * 389) % W}" cy="${(i * 677) % 1500}" r="${2 + (i % 4)}" opacity="${0.4 + (i % 6) / 10}"/>`).join("")}</g><path d="M0 1500q300 -120 540 -40t540 -60V1920H0z" fill="#1b263b"/><path d="M0 1650q360 -90 700 -10t380 -40V1920H0z" fill="#0b132b"/>`,
};

export function sceneArt(scene: Scene): string {
  return svgUrl(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}" width="${W}" height="${H}">${SCENES[scene]}</svg>`);
}

/** Imagem genérica para um arquivo publicado que o simulador não conhece. */
export function placeholderArt(label: string): string {
  return svgUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${W} ${H}"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#134e4a"/><stop offset="1" stop-color="#0f766e"/></linearGradient></defs><rect width="${W}" height="${H}" fill="url(#g)"/><rect x="290" y="760" width="500" height="380" rx="40" fill="none" stroke="#fff" stroke-width="24" opacity=".8"/><circle cx="420" cy="880" r="46" fill="#fff" opacity=".8"/><path d="M310 1110 470 960 580 1060 660 990 770 1110z" fill="#fff" opacity=".8"/><text x="540" y="1260" text-anchor="middle" font-family="Segoe UI, sans-serif" font-size="44" fill="#fff" opacity=".85">${label.replace(/[<&>"]/g, "")}</text></svg>`,
  );
}
