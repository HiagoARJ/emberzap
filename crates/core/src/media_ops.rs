//! Comandos de mídia além do download: miniaturas que faltam e o painel de figurinhas/GIFs.

use crate::bridge::Reply;
use crate::model::{Jid, MessageKey};

#[derive(Clone, Debug)]
pub enum MediaCommand {
    /// Busca em segundo plano as miniaturas que faltam nessas mensagens (CDN do WhatsApp ou o
    /// arquivo já baixado) e grava com `ChatStore::set_media_thumbnail`; avisa com
    /// `MessagesChanged`. Pedidos repetidos e falhas já conhecidas são ignorados.
    FetchThumbnails { keys: Vec<MessageKey> },
    /// Baixa a imagem grande da prévia de link dessas mensagens (`ChatStore::link_preview`) e
    /// grava com `ChatStore::set_link_preview_path`; avisa com `MessagesChanged`.
    FetchLinkImages { keys: Vec<MessageKey> },
    /// Baixa (uma vez) o áudio da figurinha com som e devolve o arquivo para tocar.
    FetchStickerAudio {
        key: MessageKey,
        reply: Reply<std::path::PathBuf>,
    },
    /// Reenvia a figurinha/GIF da mensagem `source` (já gravada) para `chat`, reaproveitando o
    /// arquivo no CDN quando ainda vale (senão refaz o upload do arquivo local).
    SendExisting {
        chat: Jid,
        source: MessageKey,
        quoted: Option<MessageKey>,
        reply: Reply<()>,
    },
    /// Marca ou desmarca como favorita a figurinha da mensagem `source` no app state
    /// (sincroniza com o celular).
    SetStickerFavorite {
        source: MessageKey,
        favorite: bool,
        reply: Reply<()>,
    },
}

impl MediaCommand {
    /// Responde com erro quem espera resposta. A busca de miniaturas sem conexão é só
    /// descartada (a interface pede de novo ao reler a conversa), por isso também `true`.
    pub fn reject(&self, message: &str) -> bool {
        match self {
            Self::FetchThumbnails { .. } | Self::FetchLinkImages { .. } => {}
            Self::SendExisting { reply, .. } | Self::SetStickerFavorite { reply, .. } => {
                reply.send(Err(message.to_owned()));
            }
            Self::FetchStickerAudio { reply, .. } => {
                reply.send(Err(message.to_owned()));
            }
        }
        true
    }
}
