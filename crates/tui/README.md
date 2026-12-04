# ferrozap-tui

Cliente de terminal (ratatui + crossterm) do ferrozap, alternativa leve à interface gráfica.

```
cargo run -p ferrozap-tui                # sessão real
cargo run -p ferrozap-tui -- --demo      # conversas falsas, sem rede, nada em disco
cargo run -p ferrozap-tui -- --demo --pair   # demonstração começando pela tela de pareamento
cargo run -p ferrozap-tui --no-default-features -- --demo   # sem compilar store/wa/desktop
```

## Sessão compartilhada com o app gráfico

Sem `--demo`, a TUI usa **o mesmo diretório de dados** do ferrozap gráfico
(`%LOCALAPPDATA%\ferrozap`): o banco `chats.db` e a sessão do WhatsApp. Assim não é
preciso parear de novo, mas **os dois não podem rodar ao mesmo tempo**: duas conexões
com a mesma identidade de dispositivo derrubam uma à outra e as duas escreveriam no
mesmo banco. Feche um antes de abrir o outro.

Os logs vão para `%LOCALAPPDATA%\ferrozap\tui.log` (nível em `FERROZAP_LOG`, padrão
`info`), porque qualquer coisa no terminal estragaria a tela.

## Atalhos

| Tecla | Ação |
|---|---|
| Tab / Shift+Tab | alterna foco: lista → campo de mensagem → conversa |
| ↑↓ / j k | navega |
| Enter | abre a conversa / envia |
| Alt+Enter, Shift+Enter, Ctrl+J | quebra linha (o Windows Terminal usa Alt+Enter para tela cheia; use Ctrl+J) |
| / | busca na lista (ignora acentos) |
| PgUp | carrega mensagens anteriores |
| r / e / d / E | responder / reagir / apagar (suas) / editar (suas) |
| o ou Enter na conversa | baixa e abre a mídia com o app padrão |
| Esc | volta / cancela |
| ? ou F1 | ajuda |
| q ou Ctrl+C | sai (manda `Shutdown` ao backend) |

Na tela de pareamento, `p` troca o QR pelo pareamento com número de telefone.

## Estrutura

- `app.rs`: estado e reação a teclas/eventos; só depende de `ferrozap-core`.
- `ui.rs`: desenho; testado com o `TestBackend` do ratatui.
- `demo.rs`: `ChatStore` em memória e backend falso (eco com Pending→Sent→Delivered→Read).
- `wiring.rs`: montagem com `ferrozap-store`, `ferrozap-wa` e `ferrozap-desktop`, atrás da feature `full` (padrão).
