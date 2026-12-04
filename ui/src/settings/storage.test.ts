import { describe, expect, it } from "vitest";
import { formatBytes, tidySummary } from "./AutoDownload";

describe("Armazenamento", () => {
  it("formata tamanhos em pt-BR", () => {
    expect(formatBytes(512)).toBe("1 KB");
    expect(formatBytes(3.5 * 1024 * 1024)).toBe("3,5 MB");
    expect(formatBytes(581.6 * 1024 * 1024)).toBe("582 MB");
    expect(formatBytes(2.25 * 1024 * 1024 * 1024)).toBe("2,3 GB");
  });

  it("resume o que a limpeza fez", () => {
    expect(tidySummary({ moved: 785, deduplicated: 158, filesRemoved: 293, bytesRemoved: 420 * 1024 * 1024, statusesRemoved: 1 })).toBe(
      "785 arquivos organizados, 158 repetidos juntados, 293 apagados (420 MB), 1 status expirado",
    );
    expect(tidySummary({ moved: 0, deduplicated: 0, filesRemoved: 0, bytesRemoved: 0, statusesRemoved: 0 })).toBe("Já estava tudo em ordem.");
  });
});
