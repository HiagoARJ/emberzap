# Contribuindo com o EmberZap

Obrigado pelo interesse! Este guia resume como o projeto é organizado e o que conferir
antes de enviar uma mudança. Antes de mexer em algo grande, leia
[docs/arquitetura.md](docs/arquitetura.md).

## Ambiente

- Rust estável recente (edition 2024), toolchain **MSVC** e Build Tools do Visual Studio
  com C++; Node.js 20+ e pnpm (veja o [README](README.md#como-compilar)).
- `ferrozap` é o codinome interno: aparece nos nomes das crates, na pasta de dados e no
  executável. O nome do produto é EmberZap.

Para trabalhar sem conta e sem rede:

```powershell
pnpm --dir ui dev                                  # interface no navegador, dados simulados
.\target\release\ferrozap.exe --demo               # app completo em demonstração
cargo run -p ferrozap-tui -- --demo                # terminal
```

**Não teste com o seu número principal.** Use um número secundário: clientes não
oficiais podem levar a suspensão (veja o aviso no README).

## Antes de enviar

```powershell
cargo fmt --all --check
cargo test --workspace
pnpm --dir ui build              # inclui a checagem de tipos (tsc)
pnpm --dir ui exec vitest run
```

## Convenções

- **Idioma**: código (tipos, funções, variáveis) em inglês; comentários, documentação,
  mensagens de log/erro e textos da interface em **português do Brasil**.
- **Comentários** explicam o *porquê* (restrições do protocolo, do Windows, do SQLite),
  não repetem o que o código diz.
- **Erros**: `anyhow::Result` com `.context(...)` descrevendo o que se tentava fazer.
  Nada de `unwrap()` fora de testes, exceto em invariantes óbvias, com comentário.
- **Logs**: nunca registre conteúdo de mensagens, chaves, tokens ou números completos
  (o logger do app já mascara JIDs e telefones, mas não conte só com isso).
- **Contrato com a interface**: os tipos de `src-tauri/src/dto.rs` espelham
  `ui/src/lib/types.ts`; mudou um, mude o outro (o teste `dtos_match_types_ts` confere).
- **Específico do Windows**: atrás de `#[cfg(windows)]`, com uma implementação vazia para
  os outros sistemas.
- **Banco de dados**: o esquema evolui só por novas entradas em `MIGRATIONS`
  (`crates/store`). Nunca edite uma migração já publicada nem reordene os códigos
  numéricos dos enums gravados em disco.
- **Marcas**: nada de logotipos, sons, fundos ou outros arquivos do WhatsApp/Meta no
  repositório. Ícones e imagens novos precisam ser desenhos próprios ou ter licença livre.

## Onde mexer

| Quero… | Onde |
|---|---|
| mudar o que a interface mostra | `ui/src` |
| um comando novo para a interface | `src-tauri/src/commands.rs` (e `ui/src/lib/ipc.ts`) |
| tratar um novo tipo de mensagem/evento do WhatsApp | `crates/wa`, e talvez `crates/core` (modelo) e `crates/store` (colunas) |
| notificações, bandeja, janela, ícones | `src-tauri/src` (`notify.rs`, `toast.rs`, `tray.rs`, `window.rs`, `app_icon.rs`) |
| áudio | `crates/media` |
| automação/exportação | `crates/cli` |

## Testes

- `crates/store` testa contra SQLite em memória: toda mudança de esquema ou de semântica
  do `ChatStore` precisa de teste ali.
- A conversão do protocolo (`crates/wa`) deve ser testável sem rede.
- Telas: as páginas de laboratório (`ui/src/*/lab.html`) mostram componentes com dados de
  exemplo; descreva como testou e anexe uma captura se mudou algo visual.

## Licença

Ao contribuir, você concorda em licenciar sua contribuição sob a [licença MIT](LICENSE) do projeto.
