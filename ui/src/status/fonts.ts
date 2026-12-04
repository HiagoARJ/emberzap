/**
 * Fontes e cores dos status de texto. `font` (0–5) do contrato vira uma família do sistema.
 *
 *   statusFont(font) → { family, weight, label }
 *   STATUS_COLORS    → fundos do editor (o 1º é o padrão)
 */
export interface StatusFontSpec {
  family: string;
  weight: number;
  label: string;
}

export const STATUS_FONTS: StatusFontSpec[] = [
  { family: '"Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif', weight: 600, label: "Padrão" },
  { family: 'Georgia, "Times New Roman", serif', weight: 400, label: "Serifada" },
  { family: '"Segoe Print", "Comic Sans MS", cursive', weight: 400, label: "Manuscrita" },
  { family: 'Consolas, "Cascadia Mono", "Courier New", monospace', weight: 400, label: "Máquina" },
  { family: '"Segoe Script", "Brush Script MT", cursive', weight: 400, label: "Cursiva" },
  { family: 'Impact, "Arial Black", "Segoe UI Black", sans-serif', weight: 400, label: "Cartaz" },
];

export function statusFont(font: number | null | undefined): StatusFontSpec {
  const i = Math.max(0, Math.min(STATUS_FONTS.length - 1, Math.trunc(font ?? 0)));
  return STATUS_FONTS[i]!;
}

export const STATUS_COLORS = [
  "#7e57c2",
  "#5c6bc0",
  "#1e88e5",
  "#00897b",
  "#43a047",
  "#c0ca33",
  "#f9a825",
  "#fb8c00",
  "#e53935",
  "#d81b60",
  "#8e24aa",
  "#6d4c41",
  "#546e7a",
  "#263238",
];

/**
 * Tamanho do texto pelo comprimento, como fração da largura do cartão (frase curta enorme,
 * parágrafo menor). Use com `container-type: inline-size`: `font-size: ${k * 100}cqw`.
 */
export function statusTextScale(text: string): number {
  const n = [...text].length;
  return n <= 20 ? 0.105 : n <= 60 ? 0.085 : n <= 140 ? 0.066 : n <= 300 ? 0.052 : 0.042;
}
