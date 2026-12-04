# Avisos de terceiros

O código do EmberZap é distribuído sob a [licença MIT](LICENSE). Ele usa bibliotecas de
terceiros, cada uma com a sua licença; as principais estão abaixo. A lista completa das
dependências e versões está em `Cargo.lock` (Rust) e `ui/pnpm-lock.yaml` (interface).

## Código copiado e ajustado neste repositório

### `vendor/wacore` e `vendor/waproto` (whatsapp-rust 0.7.0)

Cópias das crates `wacore` e `waproto` do projeto
[whatsapp-rust](https://github.com/jlucaso1/whatsapp-rust), com dois ajustes para
figurinhas com som: campos extras no protobuf (`vendor/waproto/build.rs`) e a
classificação de envio que abre esse tipo de mensagem (`vendor/wacore/src/send/classify.rs`).
Licença MIT, Copyright (c) 2025 João Lucas de Oliveira Lopes; o texto completo está em
`vendor/wacore/LICENSE` e `vendor/waproto/LICENSE`.

## Dependências com licenças que pedem atenção

| Biblioteca | Licença | Observação |
|---|---|---|
| [Symphonia](https://github.com/pdeljanov/Symphonia) (`symphonia*`), `symphonia-opus` | MPL-2.0 | Decodificação de áudio. Usadas sem modificação; o código-fonte está no crates.io. |
| `cssparser`, `selectors`, `dtoa-short`, `option-ext` | MPL-2.0 | Dependências indiretas do Tauri/WebView. Sem modificação. |
| [Noto Color Emoji](https://github.com/googlefonts/noto-emoji) (`@fontsource/noto-color-emoji`) | SIL Open Font License 1.1 | Fonte de emoji embutida na interface. |
| [Lucide](https://lucide.dev) (`lucide-react`) | ISC | Ícones da interface. |
| `self_cell`, `r-efi` | Apache-2.0 / MIT (com opção GPL/LGPL) | Usadas pela opção permissiva. |

As demais dependências usam licenças permissivas (MIT, Apache-2.0, BSD, ISC, Zlib,
Unicode, 0BSD, CC0 e semelhantes).

## Marcas

"WhatsApp" é marca registrada da WhatsApp LLC / Meta Platforms, Inc. O EmberZap não é
afiliado, autorizado nem apoiado por elas; o nome aparece só para descrever a
compatibilidade. O emblema do EmberZap e os demais ícones deste repositório são desenhos
próprios do projeto.
