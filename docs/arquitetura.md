# Arquitetura do EmberZap

Este documento explica como as peças se encaixam e por que foram desenhadas
assim. Para compilar e usar, veja o [README](../README.md).

> [!NOTE]
> O app desktop é o de `src-tauri` (Tauri 2), com a interface React de `ui/`. A primeira
> interface, em egui (`crates/ui`, `crates/app`), foi removida na versão 0.1.4; o
> contrato `Command`/`Event` e o `ChatStore` não mudaram.

## Visão geral

```mermaid
graph LR
    subgraph app["emberzap-app (src-tauri)"]
        UI["interface React<br/>(WebView2)"]
        CMD["commands do Tauri"]
    end
    subgraph backend["thread do backend"]
        WA["emberzap-wa<br/>(runtime tokio)"]
        WR[("whatsapp-rust")]
    end
    DB[("emberzap-store<br/>chats.db")]
    OS["Windows<br/>(toasts, bandeja, barra de tarefas)"]

    UI -- "invoke" --> CMD
    CMD -- "Command (canal mpsc)" --> WA
    WA -- "Event (EventSink)" --> CMD
    CMD -- "wa://event" --> UI
    WA -- "grava" --> DB
    CMD -- "lê" --> DB
    WA <--> WR
    CMD -- "notificações" --> OS
```

O workspace tem dez pacotes. Só um deles, `emberzap-core`, é conhecido por
todos; os outros dependem dele e não uns dos outros (a exceção são os binários,
que montam as peças):

| Crate | Depende de | Responsabilidade |
|---|---|---|
| `emberzap-core` | `tokio` (só `sync`) | modelo de domínio, `Command`/`Event`, trait `ChatStore` |
| `emberzap-store` | core, `rusqlite` | `SqliteChatStore`: o `ChatStore` em SQLite |
| `emberzap-wa` | core, media (`probe` da nota de voz), `whatsapp-rust`, `tokio` | backend de protocolo: traduz WhatsApp ⇄ contrato do core |
| `emberzap-demo` | core, store | backend de demonstração (`--demo`), sem conta do WhatsApp |
| `emberzap-desktop` | core, `windows` | toasts, instância única, ícone, selo na barra de tarefas, pasta de dados |
| `emberzap-media` | core | áudio |
| `emberzap-tui` | core (+ store, wa, desktop com a feature `full`) | cliente de terminal |
| `emberzap-cli` | core, export (+ store, wa, desktop com a feature `full`) | automação e exportação |
| `emberzap-export` | core, `zip` | "Exportar conversa" (txt do WhatsApp, HTML, JSON, `.zip` com mídia), usado pela CLI e pelo app |
| `emberzap-app` (`src-tauri`) | core, store, wa, demo, desktop, media, export | o app: escolhe o backend (real ou `--demo`), abre a janela e expõe os commands à interface React |

Consequência prática: dá para trocar o armazenamento (outro banco, memória) ou
o backend (demonstração, outro protocolo) sem tocar na interface, e a interface,
a TUI e a CLI compartilham exatamente o mesmo backend.

## O contrato do core

Os três módulos de `crates/core/src`:

- **`model.rs`** — `Chat`, `Message`, `MessageKey`, `MessageContent`, `Media`,
  `Contact`, `Reaction`, `Quoted`, `ChatPatch`, enums de tipo e status.
- **`bridge.rs`** — `Command` (interface → backend), `Event` (backend → interface),
  `ConnectionState`, `CommandSender`/`CommandReceiver` (um `tokio::sync::mpsc`
  ilimitado), `EventSink` e `NotifySink` (closures `Fn + Send + Sync`).
- **`store.rs`** — a trait `ChatStore: Send + Sync`, com métodos síncronos.

### O backend grava; a interface relê

O fluxo é sempre o mesmo:

1. A interface envia um `Command` (ex.: `SendText`) pelo `CommandSender`. O envio
   não bloqueia e não tem resposta.
2. O backend executa e **grava o efeito no `ChatStore`** — inclusive o estado
   intermediário: uma mensagem enviada entra como `MessageStatus::Pending` antes
   de ir para a rede.
3. O backend emite um `Event` **sem dados**, só dizendo o que mudou:
   `ChatsChanged`, `MessagesChanged { chat }`, `ContactsChanged`.
4. A interface, ao receber o evento, **relê do armazenamento** o que está na tela.

Por que não mandar a mensagem nova dentro do evento?

- **Uma única fonte da verdade.** O banco é o estado; a interface é uma visão
  dele. Não existe uma segunda cópia em memória para ficar inconsistente (por
  exemplo, um recibo de "lido" que chegou antes da própria mensagem, ou uma
  edição de uma mensagem que a interface não carregou).
- **Ordem e duplicatas deixam de importar.** Vários eventos seguidos viram uma
  releitura só; um evento perdido é corrigido pelo próximo. A interface pode
  agrupar (`coalesce`) eventos do mesmo quadro sem medo.
- **O que a interface mostra é o que sobrevive a um reinício.** Se apareceu na
  tela, está no disco. A sincronização do histórico (milhares de mensagens) usa
  `upsert_messages` em uma transação e um único evento no fim.
- **Vários clientes, um contrato.** A TUI, a CLI e o modo demonstração consomem
  os mesmos eventos e o mesmo `ChatStore`, sem que o backend saiba quem está ouvindo.

O custo é reler do SQLite a cada mudança. Na prática, a interface relê só a
página visível da conversa aberta (`list_messages` com `limit`) e a lista de
conversas, que são consultas indexadas de milissegundos.

Eventos que **carregam dados** são os efêmeros, que não vão para o banco:
`Connection` (QR code, código de pareamento, estado), `Activity` (digitando/gravando),
`Presence`, `MediaDownloaded` (o caminho também foi gravado com `set_media_path`),
`MediaFailed` (falha de download, no lugar de `Error`), `Account` (número e nome
da conta, ao conectar e quando o nome muda), `IdentityChanged` (código de segurança de
um contato mudou; a interface decide se grava o aviso), `ReactionReceived` (reação ao vivo
a uma mensagem da conta, para notificar) e `Error`.

### Consultas com resposta (`Reply`)

Perfil, privacidade, bloqueios e mensagens temporárias precisam devolver dados (ou um
erro para mostrar no lugar). Esses `Command` levam um `Reply<T>`, criado com
`Reply::channel()`: o backend responde uma vez (`reply.send(Ok(..))`) e quem pediu espera
o `ReplyReceiver<T>` (um `tokio::sync::oneshot`, com prazo de 30 s no app Tauri). O
`oneshot` fica num `Arc<Mutex<Option<_>>>` porque `Command` é `Clone`; a primeira
resposta vale. Sem conexão, o backend responde com erro (`Command::reject`); se ele soltar
o comando sem responder, o receptor recebe `RecvError`, tratado como "sem resposta".

### Ações de conversa

`SetPinned`, `SetArchived`, `SetMuted` e `MarkUnread` são otimistas: o backend grava o
`ChatPatch`, emite `ChatsChanged`, envia a mutação de app state e, se ela falhar, grava o
patch inverso e emite `Error`. `DeleteChat`, `ClearChat` e `DeleteForMe` não têm como ser
desfeitos, então primeiro o servidor aceita e depois o store apaga. O WhatsApp fixa no
máximo 3 conversas (`MAX_PINNED`). "Marcar como não lida" é representado como
`unread = max(unread, 1)`: o store não tem uma marca separada para a bolinha sem número.
As mesmas ações feitas no celular chegam como eventos de app state (`PinUpdate`,
`ArchiveUpdate`, `MuteUpdate`, `MarkChatAsReadUpdate`, `DeleteChatUpdate`,
`ClearChatUpdate`, `DeleteMessageForMeUpdate`) e aplicam o mesmo patch.

No logout confirmado o backend esvazia o `chats.db` (`ChatStore::clear_all`)
e as pastas `media\` e `avatars\`, para a próxima conta não ver nada da anterior.

### Regras do `ChatStore` que o backend pode assumir

Estão documentadas na própria trait; as mais importantes:

- `upsert_message` cria o chat se preciso, atualiza `last_ts`/`last_preview`
  quando a mensagem é a mais recente, **preserva** reações e `local_path` numa
  substituição e não mexe em `unread` (o backend chama `add_unread` à parte).
- `set_message_status` **nunca regride** (recibos chegam fora de ordem), exceto
  `Pending → Failed`.
- `upsert_contact` não apaga campos com `None`; `ChatPatch` só aplica os campos presentes.
- `list_chats_with_last` traz a lista com a última mensagem de cada conversa numa
  consulta só (subconsulta por rowid no índice `messages_by_time`); a lista do app Tauri
  monta `lastMessage` daí e da agenda carregada uma vez, sem consulta por conversa.
- `list_gallery` pagina por cursor (a chave da última mensagem vista) na ordem total
  (critério, timestamp, chat, id, from_me); os índices parciais `messages_media_by_*`
  cobrem as abas de mídia e documentos. A busca usa `LIKE`, que só ignora caixa em ASCII.

## Threads e runtime

```mermaid
graph TB
    main["main()<br/>thread principal"] -->|"tauri::Builder::run"| loop["loop de eventos do Tauri<br/>(janela, WebView2, bandeja)"]
    loop -->|"start_backend(sink)"| spawn["emberzap_wa::spawn<br/>(ou emberzap_demo::spawn_in)"]
    spawn --> bt["thread do backend<br/>runtime tokio"]
    bt --> blocking["spawn_blocking<br/>chamadas ao SQLite"]
    bt -->|"sink(Event)"| emit["events.rs<br/>emite wa://event"]
    emit --> webview["interface React"]
    emit --> notify["thread de notificações<br/>(notify.rs)"]
```

- **Tauri na thread principal.** O loop de eventos do Tauri é dono da janela (o Windows
  entrega as mensagens da janela à thread que a criou). Ao sair, `lifecycle.rs` envia
  `Command::Shutdown` e espera o backend terminar antes do `exit`.
- **tokio na thread do backend.** `emberzap-wa` cria o próprio runtime numa thread
  dedicada, separado do runtime do Tauri, e um travamento no protocolo não congela a janela.
- **O `EventSink` pode ser chamado de qualquer thread.** O do app (`events.rs`) converte o
  `Event` em `BackendEvent`, emite `wa://event` para a interface e repassa à thread de
  notificações o que interessa a ela.
- **SQLite fora do executor.** O `ChatStore` é síncrono; dentro do backend toda
  chamada passa por `tokio::task::spawn_blocking` (helper `with_store` em
  `crates/wa/src/outbound.rs`). O `SqliteChatStore` serializa o acesso com um
  `Mutex<Connection>`, usa WAL (leituras da interface não esperam escritas longas)
  e `busy_timeout` de 5 s.
- **Leituras da interface** passam pelos commands do Tauri, que leem o store em
  `spawn_blocking` (helper `blocking` em `src-tauri/src/commands.rs`): são consultas
  pequenas e indexadas. Se alguma ficar lenta, o lugar de otimizar é a consulta.
- **Notificações** têm uma thread própria (`src-tauri/src/notify.rs`): ela relê o store
  para decidir se a mensagem merece toast e chama `toast.rs`, que fala com o WinRT.

## Modelo de dados

Esquema em `crates/store/src/lib.rs` (`MIGRATIONS`), versionado por `PRAGMA user_version`:

```mermaid
erDiagram
    chats ||--o{ messages : contem
    messages ||--o{ reactions : recebe
    chats {
        TEXT jid PK
        INTEGER kind
        TEXT name
        INTEGER last_ts
        TEXT last_preview
        INTEGER unread
        INTEGER archived
        INTEGER pinned
        INTEGER muted_until
        INTEGER ephemeral_secs
    }
    messages {
        TEXT chat PK
        TEXT id PK
        INTEGER from_me PK
        TEXT sender
        INTEGER timestamp
        INTEGER status
        INTEGER content_type
        TEXT body
        BLOB media_opaque
        TEXT media_local_path
    }
    reactions {
        TEXT chat PK
        TEXT msg_id PK
        INTEGER from_me PK
        TEXT sender PK
        TEXT emoji
        INTEGER ts
    }
    contacts {
        TEXT jid PK
        TEXT name
        TEXT push_name
        TEXT avatar_path
    }
```

**Status e canais.** Status (`status@broadcast`) não viram conversa: ficam nas tabelas
`statuses` e `status_mutes` (migração 5), com a mesma `MessageKey` das mensagens
(`chat = status@broadcast`), então `DownloadMedia` serve para eles. Expiram em 24 h (limpeza
periódica no backend e ao listar). Os canais seguidos são conversas `…@newsletter`; como o
history sync não traz as mensagens deles, no primeiro `Connected` da sessão o backend lista os
canais seguidos e busca as mensagens recentes (`crates/wa/src/channels.rs`).

Pontos que costumam confundir:

- **`Jid` é texto**, sem sufixo de dispositivo: `5511…@s.whatsapp.net`, `…@g.us`
  (grupo), `…@lid` (identificador oculto), `…@newsletter` (canal). `ChatKind::from_jid`
  deduz o tipo pelo servidor.
- **A chave de uma mensagem é `(chat, id, from_me)`**, não só o `id`: o WhatsApp
  não garante IDs únicos entre remetentes.
- **`MessageContent` vira colunas planas** (`content_type` + colunas de texto,
  mídia, localização, contato). Os códigos numéricos dos enums vão para o disco:
  não reordene.
- **`messages_by_time (chat, timestamp, id, from_me)`** cobre a paginação
  (`list_messages(chat, before, limit)`) sem ordenação extra.
- Timestamps são **Unix em segundos**. `muted_until = i64::MAX` é "silenciado para sempre".
- `Chat.last_preview` é mantido pelo armazenamento a partir de `MessageContent::preview()`.

## Decisões

### `rusqlite` fixado em 0.39

A `whatsapp-rust` (feature `sqlite-storage`) guarda a sessão num SQLite próprio,
pela crate `whatsapp-rust-sqlite-storage` (que usa `diesel`), e com isso depende
do `libsqlite3-sys` **0.37**. O `libsqlite3-sys` declara
`links = "sqlite3"`, e o Cargo só permite **um** pacote com o mesmo `links` no
grafo inteiro: se o `emberzap-store` usasse um `rusqlite` que puxa outro
`libsqlite3-sys`, a resolução de dependências falha. O `rusqlite` 0.39 é o que
usa o `libsqlite3-sys` 0.37; os dois compartilham a mesma cópia do SQLite
compilada (`bundled`).

**Ao atualizar a `whatsapp-rust`**, confira qual `libsqlite3-sys` ela pede
(`cargo tree -i libsqlite3-sys`) e mova o `rusqlite` junto.

### `whatsapp-rust` sem as features padrão

A feature padrão `simd` usa `portable_simd`, que só existe no Rust nightly. O
`emberzap-wa` liga explicitamente só o que precisa (`sqlite-storage`,
`tokio-transport`, `tokio-runtime`, `ureq-client`, `tokio-native`) para compilar
no stable.

### `Media.opaque`

Para baixar uma mídia depois, o WhatsApp exige os dados do submessage original
(URL/`direct_path`, `media_key`, hashes, tamanho, mime). Em vez de espelhar esses
campos no modelo do core — que então teria de acompanhar o protocolo —,
`Media.opaque` guarda o **submessage protobuf serializado**, que só o
`emberzap-wa` interpreta. O formato (1 byte de tag + protobuf, com o
`context_info` zerado) está documentado em `crates/wa/src/convert.rs`.

Consequências: o core e o store tratam `opaque` como bytes (coluna `media_opaque
BLOB`); outra implementação de backend pode usar o campo como quiser; e
mudar o formato exige continuar lendo o antigo (os bytes ficam no disco).

### Um banco para a demonstração

`--demo` abre `demo.db` em vez de `chats.db`, e a TUI em modo demonstração usa
um armazenamento em memória: dados falsos nunca se misturam com os reais.

### Ícone e versão do `.exe`

O `tauri-build` embute o ícone (`src-tauri/icons`) e a versão do workspace no `.exe`.
Quando o usuário escolhe outro ícone, `src-tauri/src/shell_icon.rs` regrava o recurso de
ícone do próprio executável.

### Notificações sem atalho obrigatório

Um app Win32 não empacotado precisa de um AppUserModelID para mostrar toasts. O
`emberzap-desktop` registra o ID (`emberzap.Desktop`) em
`HKCU\Software\Classes\AppUserModelId\emberzap.Desktop` (valores `DisplayName` e
`IconUri`, este apontando para `%LOCALAPPDATA%\emberzap\notification-icon.png`),
o que funciona sem instalador. O ID vem de
`emberzap_desktop::app_user_model_id("EmberZap")` (`EmberZap.Desktop`; era `emberzap.Desktop`, apagado na inicialização porque o Windows guardava o nome antigo); se ele mudar, mude também o
`AppUserModelID` em `packaging/emberzap.iss`.

O instalador cria o atalho do Menu Iniciar com o **mesmo** ID
(`System.AppUserModel.ID`) e, na desinstalação, apaga a chave acima. O processo
**não** chama `SetCurrentProcessExplicitAppUserModelID`: aberto pelo atalho, o
Windows associa a janela ao ID do atalho; aberto direto pelo `.exe` (ex.: o
`.zip` portátil ou `cargo run`), o botão da barra de tarefas pode não se agrupar
com um atalho fixado. Os toasts funcionam nos dois casos.

Selo de não lidas e botão piscando usam `ITaskbarList3`/`FlashWindowEx`
(`set_taskbar_badge`, `flash_taskbar`). O ícone na bandeja fica em `src-tauri/src/tray.rs`.

## Como adicionar uma funcionalidade ponta a ponta

Exemplo: **fixar/desafixar uma conversa** a partir do app.

1. **Contrato (`emberzap-core`)** — acrescente a variante em `Command`:
   ```rust
   /// Fixa ou desafixa a conversa em todos os aparelhos.
   SetPinned { chat: Jid, pinned: bool },
   ```
   Se o dado ainda não existe no modelo, acrescente o campo em `model.rs` (aqui
   `Chat.pinned` e `ChatPatch.pinned` já existem). Mudar o core quebra a
   compilação de todos os `match` exaustivos — é intencional: o compilador lista
   o que falta (backend real, `emberzap-demo`, demonstração da TUI).

2. **Armazenamento (`emberzap-store`)** — se precisou de coluna nova, acrescente
   uma **nova** entrada em `MIGRATIONS` (`ALTER TABLE …`), atualize as constantes
   de colunas e a leitura/escrita, e escreva o teste em `crates/store/src/tests.rs`.
   Para o exemplo nada muda: `patch_chat` com `ChatPatch { pinned: Some(true), .. }` já resolve.

3. **Backend (`emberzap-wa`)** — trate o comando no despacho de
   `crates/wa/src/outbound.rs`: chame a `whatsapp-rust` (app state "pin"), e só
   depois do sucesso grave com `with_store(ctx, …patch_chat…)` e emita
   `Event::ChatsChanged`. Em erro, `ctx.error("Fixar conversa", err)` vira um
   `Event::Error` que a interface mostra como aviso.
   Trate também o caminho de **entrada**: quando outro aparelho fixar a conversa,
   o evento de app state que chega deve aplicar o mesmo `patch_chat` e emitir o mesmo evento.

4. **Demonstração** — implemente o comando nos backends falsos (`crates/demo`,
   `crates/tui/src/demo.rs`) gravando direto no store, para a funcionalidade
   poder ser testada sem conta.

5. **App e interface (e TUI/CLI se fizer sentido)** — crie o command em
   `src-tauri/src/commands.rs` que envia `Command::SetPinned { … }`, exponha em
   `ui/src/lib/ipc.ts` (e no simulador `ui/src/lib/mock.ts`) e adicione a ação no menu de
   contexto da conversa. **Não** altere o estado local otimisticamente: a lista se
   reordena sozinha quando chegar o `ChatsChanged` e a lista for relida.

6. **Verificação** — `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`,
   `cargo test --workspace`, e teste manual com `--demo` e com um número secundário.

Regra geral: **se o usuário deve ver depois de reiniciar, vai para o store e a
interface relê; se é passageiro (digitando, presença, QR), vai no evento.**

## Pastas em disco

`emberzap_desktop::data_dir()` → `%LOCALAPPDATA%\emberzap` (Linux:
`$XDG_DATA_HOME/emberzap` ou `~/.local/share/emberzap`):

| Caminho | Quem grava | Conteúdo |
|---|---|---|
| `chats.db` | `emberzap-store` | conversas, mensagens, reações, contatos |
| `demo.db` | `emberzap-store` (app com `--demo`) | dados falsos da demonstração |
| `session.db` | `whatsapp-rust` (via `emberzap-wa`) | chaves e estado do aparelho vinculado |
| `media\` | `emberzap-wa` (`storage.rs`) | mídia baixada, em pastas: `stickers\` (uma cópia por figurinha, pelo SHA-256), `chats\<contato>\`, `groups\<grupo>\`, `community\<nome>\` (canais e grupos de comunidade, apagada depois do prazo), `status\<pessoa>\` (sai quando o status expira), `status\salvos\<pessoa>\` e `links\` |
| `avatars\` | `emberzap-wa` | fotos de perfil |
| `notification-icon.png` | `emberzap-desktop` | ícone dos toasts |
| `logs\emberzap.log` (+ `.1`…`.4`) | app Tauri (`logging.rs`) | log de diagnóstico, 5 MB por arquivo, JIDs/números mascarados |
| `stickers\favorites.json` | app Tauri (`stickers.rs`) | figurinhas favoritas (a lib não entrega as do celular) |

O download automático de mídia segue as regras de `settings.json` (`autoDownload*`): o app
cria um `emberzap_wa::AutoDownload` (um `Arc<RwLock<..>>`) com elas, passa no `WaConfig` e o
atualiza em cada `set_settings`; o backend decide em `crates/wa/src/autodownload.rs` só para
mensagens novas (ao vivo ou da fila offline), nunca para o histórico. A mesma fila atende o
`DownloadMedia` (sem repetir um download em andamento). Miniaturas que chegam só no CDN
(`thumbnail_direct_path`, comum no histórico) são buscadas sob demanda por
`MediaCommand::FetchThumbnails`, que o app envia ao listar mensagens e a galeria
(`crates/wa/src/thumbnails.rs`).

A mesma foto ou vídeo em outra conversa vira um hard link para o arquivo já baixado (`messages.media_sha256`). Um arquivo só sai do disco quando nada no banco aponta mais para ele: a limpeza (`storage::sweep`, ao conectar e a cada 15 min) esquece a mídia de comunidade vencida, apaga os status expirados não salvos e depois remove o que sobrou. Dados de uma versão antiga, com tudo solto em `media\`, são organizados uma vez antes da sessão (marca `media\.organizado-v1`) ou pelo botão "Organizar e limpar agora" das configurações.

A CLI aceita `--data-dir` para apontar outra pasta.
