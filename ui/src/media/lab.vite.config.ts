// Build de produção só do laboratório da galeria, para medir desempenho sem o React de
// desenvolvimento (e sem o StrictMode renderizando tudo duas vezes):
//   $env:LAB_OUT="<pasta>"; pnpm --dir ui exec vite build --config src/media/lab.vite.config.ts
//   pnpm --dir ui exec vite preview --config src/media/lab.vite.config.ts   → /src/media/lab.html
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, URL } from "node:url";
import { defineConfig, mergeConfig } from "vite";
import base from "../../vite.config";

const here = (p: string) => fileURLToPath(new URL(p, import.meta.url));

export default mergeConfig(
  base,
  defineConfig({
    // Raiz em `ui/` (como o app): o Tailwind procura classes em todo o `src`, não só aqui.
    root: here("../.."),
    base: "./",
    build: {
      outDir: process.env.LAB_OUT ?? join(tmpdir(), "ferrozap-media-lab"),
      emptyOutDir: true,
      rollupOptions: { input: { lab: here("./lab.html") } },
    },
    preview: { port: 1491, strictPort: true },
  }),
);
