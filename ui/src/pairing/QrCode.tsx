// QR desenhado como um único <path> SVG: nítido em qualquer escala de DPI e sem canvas.
import QRCode from "qrcode";
import { useMemo } from "react";

export function qrPath(text: string): { size: number; d: string } {
  const qr = QRCode.create(text, { errorCorrectionLevel: "M" });
  const { size, data } = qr.modules;
  let d = "";
  for (let y = 0; y < size; y++) {
    let x = 0;
    while (x < size) {
      if (!data[y * size + x]) {
        x++;
        continue;
      }
      // Junta módulos escuros vizinhos na mesma linha: path bem menor que um quadrado por módulo.
      const start = x;
      while (x < size && data[y * size + x]) x++;
      d += `M${start} ${y}h${x - start}v1h${start - x}z`;
    }
  }
  return { size, d };
}

export function QrCode({ value, size = 264, label }: { value: string; size?: number; label?: string }) {
  const { size: n, d } = useMemo(() => qrPath(value), [value]);
  const quiet = 2;
  return (
    <svg
      width={size}
      height={size}
      viewBox={`${-quiet} ${-quiet} ${n + quiet * 2} ${n + quiet * 2}`}
      shapeRendering="crispEdges"
      role="img"
      aria-label={label ?? "QR code de pareamento"}
    >
      <rect x={-quiet} y={-quiet} width={n + quiet * 2} height={n + quiet * 2} fill="#ffffff" />
      <path d={d} fill="#111b21" />
    </svg>
  );
}
