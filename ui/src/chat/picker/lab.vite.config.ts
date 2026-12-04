// Build de PRODUÇÃO só do laboratório do painel, para medir sem o React de desenvolvimento:
//   pnpm --dir ui exec vite build -c src/chat/picker/lab.vite.config.ts --outDir <pasta>
// e sirva <pasta> com `vite preview -c src/chat/picker/lab.vite.config.ts --outDir <pasta>`.
// A página fica em /src/chat/picker/lab.html?perf=1.
import { fileURLToPath, URL } from "node:url";
import { defineConfig, mergeConfig } from "vite";
import base from "../../../vite.config";

export default mergeConfig(
  base,
  defineConfig({
    root: fileURLToPath(new URL("../../..", import.meta.url)),
    build: {
      emptyOutDir: true,
      rollupOptions: { input: { lab: fileURLToPath(new URL("./lab.html", import.meta.url)) } },
    },
    preview: { port: 1531, strictPort: true },
  }),
);
