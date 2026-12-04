<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="112" alt="Emblema do EmberZap: engrenagem laranja com um Z no centro">
</p>

<h1 align="center">EmberZap</h1>

<p align="center">
  Cliente desktop não oficial do WhatsApp para Windows, feito em Rust + Tauri.<br>
  Leve, rápido e com o histórico guardado no seu computador.
</p>

---

> [!CAUTION]
> **O EmberZap é um cliente NÃO OFICIAL.** Não tem nenhuma relação com o WhatsApp
> nem com a Meta, que não o autorizam nem o apoiam.
>
> Usar clientes de terceiros **pode violar os
> [Termos de Serviço do WhatsApp](https://www.whatsapp.com/legal/terms-of-service)**,
> e o WhatsApp pode **suspender ou banir o número** que se conectar por ele, de
> forma temporária ou permanente, sem aviso.
>
> **Recomendação: use um número secundário**, que você aceite perder. Você usa por
> sua conta e risco; veja a [licença](LICENSE) (sem garantia).

## O que é

O EmberZap se conecta à sua conta como um **aparelho vinculado**, o mesmo mecanismo
do WhatsApp Web e do app oficial para Windows, e guarda as conversas num banco SQLite
local. O protocolo vem da biblioteca open-source
[`whatsapp-rust`](https://github.com/jlucaso1/whatsapp-rust); a janela é
[Tauri 2](https://tauri.app) com a interface em React, e todo o resto (protocolo,
banco, áudio, notificações) é Rust.

Comparado ao app oficial, ele usa uma fração da memória (na casa de 60–140 MB contra
450–650 MB medidos lado a lado) e devolve a memória de vídeo quando a janela é
minimizada.

O alvo é o **Windows 10/11 x64**.

## Funcionalidades

- **Pareamento** por QR code ou por código de 8 caracteres.
- **Conversas e grupos**: fixadas, arquivadas, silenciadas, favoritas, listas e contador de não lidas.
- **Mensagens**: resposta, edição, apagar, reações, encaminhar, favoritar, menções clicáveis,
  prévia de links e "Dados da mensagem" (lida por / entregue para).
- **Mídia**: fotos (com envio em HD), vídeos, GIFs, documentos, figurinhas (inclusive
  figurinhas com som e criação de figurinhas a partir de imagem, com som opcional),
  localização e contatos.
- **Mensagens de voz**: gravação, velocidade, onda sonora e reprodução em sequência.
- **Status** e **canais**; **ligações de voz** (experimental).
- **Várias contas**: cada conta numa janela própria, todas conectadas ao mesmo tempo.
- **Notificações** do Windows com a foto da conversa, regras por grupo e silêncio.
- **Personalização**: 12 temas de cor além do padrão claro/escuro, fundos de conversa,
  ícone do programa (inclusive imagem própria), fonte de emoji, efeito Mica/Acrylic.
- **Bandeja**, início com o Windows e download automático de mídia com regras por tipo.
- **Modo demonstração** (`--demo`): conversas falsas, sem conta e sem rede.
- Também há um cliente de **terminal (TUI)** e uma **linha de comando (CLI)** para
  automação e exportação (TXT/JSON/HTML).

## Como compilar

### Requisitos (Windows)

1. **Rust** estável recente, toolchain MSVC (o projeto usa a edition 2024):
   ```powershell
   winget install --id Rustlang.Rustup -e
   rustup default stable-x86_64-pc-windows-msvc
   ```
2. **Build Tools do Visual Studio** com "Desenvolvimento para desktop com C++":
   ```powershell
   winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
   ```
3. **Node.js 20+** e **pnpm** para a interface:
   ```powershell
   winget install --id OpenJS.NodeJS.LTS -e
   npm install -g pnpm
   ```
4. O **WebView2** já vem no Windows 11 (no Windows 10, instale pelo site da Microsoft).

O SQLite é compilado junto; não precisa instalar mais nada.

### Compilar e rodar

```powershell
pnpm --dir ui install
pnpm --dir ui build
cargo build --release -p emberzap-app --features tauri/custom-protocol
.\target\release\emberzap.exe            # sua conta
.\target\release\emberzap.exe --demo     # demonstração, sem conta
```

Para desenvolver a interface no navegador, com dados simulados:
`pnpm --dir ui dev` e abra `http://localhost:1430`.

Os binários **não são assinados**: o SmartScreen pode mostrar "O Windows protegeu o
computador" na primeira execução ("Mais informações" → "Executar assim mesmo").

## Como parear

1. Abra o EmberZap. Aparece um QR code.
2. No celular: **WhatsApp → Configurações (ou ⋮) → Aparelhos conectados → Conectar um aparelho**.
3. Aponte a câmera para o QR code. Sem câmera à mão, use **"Conectar com número de
   telefone"** e digite no celular o código de 8 caracteres.

Depois de conectar, o EmberZap recebe o histórico recente que o celular envia. O
celular não precisa ficar ligado, mas o WhatsApp desconecta aparelhos vinculados se o
telefone passar cerca de 14 dias sem se conectar.

## Onde ficam os dados

Em **`%LOCALAPPDATA%\emberzap`**. Quem usou uma versão anterior, quando o projeto se
chamava ferrozap, tem a pasta antiga movida para cá sozinha na primeira abertura, sem
perder a sessão:

| O quê | Onde |
|---|---|
| Conversas, mensagens, contatos | `chats.db` (SQLite) |
| Sessão do WhatsApp (chaves do aparelho vinculado) | `session.db` |
| Mídias e fotos de perfil | `media\`, `avatars\` |
| Configurações e personalização | `settings.json`, `backgrounds\`, `icon\`, `fonts\` |
| Contas extras | `profiles\<conta>\` (lista em `accounts.json`) |
| Logs (sem conteúdo de mensagens; números mascarados) | `logs\` |

> [!IMPORTANT]
> A pasta contém as chaves da sua sessão: **quem copiar essa pasta consegue ler e
> enviar mensagens como você.** Não a compartilhe nem a sincronize em nuvem.

Para apagar tudo: saia da conta pelo app (ou desconecte o aparelho no celular), feche
o EmberZap e apague a pasta.

## Estrutura

| Pasta | Papel |
|---|---|
| [`src-tauri`](src-tauri) | App desktop (Tauri 2): janela, bandeja, notificações, comandos para a interface |
| [`ui`](ui) | Interface em React + TypeScript (Vite, Tailwind, zustand) |
| [`crates/core`](crates/core) | Contrato: modelo de domínio, canal `Command`/`Event`, trait `ChatStore` |
| [`crates/store`](crates/store) | `ChatStore` em SQLite, com migrações |
| [`crates/wa`](crates/wa) | Backend do protocolo sobre a `whatsapp-rust` |
| [`crates/media`](crates/media) | Áudio: gravação, decodificação, Opus, reprodução |
| [`crates/desktop`](crates/desktop) | Integração com o Windows (pasta de dados, instância única, barra de tarefas) |
| [`crates/demo`](crates/demo) | Backend de demonstração |
| [`crates/tui`](crates/tui), [`crates/cli`](crates/cli) | Terminal e linha de comando |
| [`vendor`](vendor) | Cópias ajustadas de `wacore` e `waproto` (da `whatsapp-rust`), ver [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) |

A interface nunca fala com o protocolo diretamente: manda **comandos** ao backend, que
executa, grava o resultado no banco e emite um **evento** dizendo o que mudou; a
interface então relê o que precisa. Mais detalhes em [docs/arquitetura.md](docs/arquitetura.md).

## Contribuindo

Veja [CONTRIBUTING.md](CONTRIBUTING.md). Antes de enviar uma mudança:

```powershell
cargo fmt --all
cargo test --workspace
pnpm --dir ui build
pnpm --dir ui exec vitest run
```

## Créditos

- [**whatsapp-rust**](https://github.com/jlucaso1/whatsapp-rust), a implementação do protocolo em Rust.
- [**whatsmeow**](https://github.com/tulir/whatsmeow) e [**Baileys**](https://github.com/WhiskeySockets/Baileys), referências do protocolo multi-device.
- [Tauri](https://tauri.app), [React](https://react.dev), [Symphonia](https://github.com/pdeljanov/Symphonia),
  [rusqlite](https://github.com/rusqlite/rusqlite), [Lucide](https://lucide.dev),
  [Noto Color Emoji](https://github.com/googlefonts/noto-emoji) e as demais dependências
  listadas no `Cargo.lock` e no `ui/pnpm-lock.yaml`.

"WhatsApp" é marca registrada da WhatsApp LLC / Meta Platforms, Inc. O nome aparece
aqui só para descrever com o que o EmberZap é compatível.

## Licença

[MIT](LICENSE) © 2026 Jose Hiago Araujo da Costa. As licenças das bibliotecas de
terceiros estão em [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
