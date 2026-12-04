//! Contrato do armazenamento local de conversas.

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::call::CallRecord;
use crate::chat_menu::{ChatListRecord, MessageMarks, MessageReceipt};
use crate::link::LinkPreview;
use crate::model::{
    Chat, ChatKind, ChatOverview, ChatPatch, Contact, GalleryQuery, GallerySort, GalleryTab, Media,
    MediaKind, Message, MessageContent, MessageKey, MessageStatus, first_url, jid_user,
};
use crate::status::StatusItem;

/// Quantas conversas o WhatsApp deixa fixar.
pub const MAX_PINNED: usize = 3;

/// Erro de fixar a 4ª conversa, mostrado como veio.
pub const PIN_LIMIT_MESSAGE: &str = "Você só pode fixar até 3 conversas.";

pub trait ChatStore: Send + Sync {
    /// Cria o chat se não existir e aplica os campos presentes em `patch`.
    fn patch_chat(&self, jid: &str, patch: &ChatPatch) -> Result<()>;
    fn get_chat(&self, jid: &str) -> Result<Option<Chat>>;
    /// Fixados primeiro, depois por `last_ts` decrescente.
    fn list_chats(&self) -> Result<Vec<Chat>>;
    fn add_unread(&self, jid: &str, count: u32) -> Result<()>;
    fn delete_chat(&self, jid: &str) -> Result<()>;

    /// Insere ou substitui a mensagem, criando o chat se preciso e atualizando
    /// `last_ts`/`last_preview` quando ela é a mais recente. Reações e
    /// `local_path` já gravados são preservados numa substituição. Não altera
    /// `unread`. Retorna `true` se a mensagem não existia.
    fn upsert_message(&self, message: &Message) -> Result<bool>;
    /// Como [`upsert_message`](Self::upsert_message), em uma única transação.
    /// Retorna quantas eram novas.
    fn upsert_messages(&self, messages: &[Message]) -> Result<usize>;
    fn get_message(&self, key: &MessageKey) -> Result<Option<Message>>;
    /// Até `limit` mensagens anteriores a `before` (ou as mais recentes quando
    /// `None`), em ordem cronológica crescente.
    fn list_messages(
        &self,
        chat: &str,
        before: Option<&MessageKey>,
        limit: usize,
    ) -> Result<Vec<Message>>;
    /// Nunca regride o status (ex.: `Read` não volta para `Delivered`),
    /// exceto de `Pending` para `Failed`.
    fn set_message_status(&self, key: &MessageKey, status: MessageStatus) -> Result<()>;
    /// Usado para edição (`edited = true`) e para apagar (`Revoked`).
    fn set_message_content(
        &self,
        key: &MessageKey,
        content: &MessageContent,
        edited: bool,
    ) -> Result<()>;
    fn set_media_path(&self, key: &MessageKey, path: &Path) -> Result<()>;
    /// `emoji = None` remove a reação daquele remetente.
    fn set_reaction(
        &self,
        key: &MessageKey,
        sender: &str,
        emoji: Option<&str>,
        ts: i64,
    ) -> Result<()>;

    /// Campos `None` em `contact` não apagam valores já gravados.
    fn upsert_contact(&self, contact: &Contact) -> Result<()>;
    fn get_contact(&self, jid: &str) -> Result<Option<Contact>>;
    fn list_contacts(&self) -> Result<Vec<Contact>>;

    // Os métodos abaixo têm implementação padrão que não faz nada, para não
    // quebrar implementações que ainda não os conhecem.

    /// Apaga a mensagem só deste aparelho ("apagar para mim"), recalculando
    /// `last_ts`/`last_preview`. Não existir não é erro.
    fn delete_message(&self, _key: &MessageKey) -> Result<()> {
        Ok(())
    }

    /// Apaga as mensagens da conversa mantendo a conversa ("limpar conversa").
    /// Com `up_to`, só as de `timestamp <= up_to` (Unix em segundos): uma
    /// limpeza antiga reaplicada pela sincronização não apaga o que veio depois.
    /// Zera `unread` quando não sobra mensagem recebida.
    fn clear_chat(&self, _jid: &str, _up_to: Option<i64>) -> Result<()> {
        Ok(())
    }

    /// Apaga tudo (conversas, mensagens, reações, contatos), usado no logout
    /// para a próxima conta não ver os dados da anterior.
    fn clear_all(&self) -> Result<()> {
        Ok(())
    }

    /// Esquece a foto de perfil gravada (a pessoa removeu a foto).
    fn clear_avatar(&self, _jid: &str) -> Result<()> {
        Ok(())
    }

    /// Duração das mensagens temporárias da conversa, em segundos;
    /// `None` quando desligadas ou desconhecidas.
    fn chat_ephemeral(&self, _jid: &str) -> Result<Option<u32>> {
        Ok(None)
    }

    /// `None` ou `Some(0)` desliga. Só altera conversas que já existem.
    fn set_chat_ephemeral(&self, _jid: &str, _seconds: Option<u32>) -> Result<()> {
        Ok(())
    }

    /// Junta a conversa `from` em `into` (ex.: `…@lid` na do telefone quando o
    /// mapeamento é descoberto depois): move mensagens e reações (as que já
    /// existem em `into` ficam como estão), soma as não lidas, mantém o nome de
    /// `into` ou, sem ele, o de `from`, e apaga `from`. Sem `from`, não faz nada.
    fn merge_chat(&self, _from: &str, _into: &str) -> Result<()> {
        Ok(())
    }

    // Status (24 h). Ficam fora de `chats`/`messages`: não aparecem como conversa.

    /// Insere ou substitui o status. Numa substituição, `viewed` nunca volta para `false`
    /// e o `local_path` já gravado é preservado. Retorna `true` se ele não existia.
    fn upsert_status(&self, _item: &StatusItem) -> Result<bool> {
        Ok(false)
    }

    fn get_status(&self, _key: &MessageKey) -> Result<Option<StatusItem>> {
        Ok(None)
    }

    /// Status com `timestamp > since`, em ordem cronológica.
    fn list_statuses(&self, _since: i64) -> Result<Vec<StatusItem>> {
        Ok(Vec::new())
    }

    /// Retorna `true` se o status existia e ainda não estava visto.
    fn set_status_viewed(&self, _key: &MessageKey) -> Result<bool> {
        Ok(false)
    }

    fn set_status_media_path(&self, _key: &MessageKey, _path: &Path) -> Result<()> {
        Ok(())
    }

    /// Apaga e devolve o status removido (para quem chama apagar o arquivo baixado).
    fn delete_status(&self, _key: &MessageKey) -> Result<Option<StatusItem>> {
        Ok(None)
    }

    /// Apaga os status com `timestamp <= before`, menos os salvos, e devolve os removidos.
    fn purge_statuses(&self, _before: i64) -> Result<Vec<StatusItem>> {
        Ok(Vec::new())
    }

    fn set_status_muted(&self, _jid: &str, _muted: bool) -> Result<()> {
        Ok(())
    }

    /// Pessoas com os status silenciados.
    fn muted_statuses(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// Grava (ou substitui, pelo `id`) uma ligação no histórico.
    fn upsert_call(&self, _record: &CallRecord) -> Result<()> {
        Ok(())
    }

    /// Até `limit` ligações, da mais recente para a mais antiga.
    fn list_calls(&self, _limit: usize) -> Result<Vec<CallRecord>> {
        Ok(Vec::new())
    }

    /// Apaga o histórico de ligações.
    fn clear_calls(&self) -> Result<()> {
        Ok(())
    }

    /// Como [`list_chats`](Self::list_chats), com a última mensagem (sem reações) e o prazo
    /// das mensagens temporárias de cada conversa. A implementação padrão faz uma consulta
    /// por conversa; a do SQLite resolve tudo numa só.
    fn list_chats_with_last(&self) -> Result<Vec<ChatOverview>> {
        self.list_chats()?
            .into_iter()
            .map(|chat| {
                let mut last = self.list_messages(&chat.jid, None, 1)?.pop();
                if let Some(message) = &mut last {
                    message.reactions.clear();
                }
                let ephemeral_secs = self.chat_ephemeral(&chat.jid)?;
                Ok(ChatOverview {
                    chat,
                    last,
                    ephemeral_secs,
                })
            })
            .collect()
    }

    /// Galeria: mensagens da aba pedida, filtradas e ordenadas, até `query.limit` (sem
    /// reações). A implementação padrão lê as conversas inteiras na memória; serve para
    /// stores pequenos e de teste.
    fn list_gallery(&self, query: &GalleryQuery) -> Result<Vec<Message>> {
        let chats = match &query.chat {
            Some(chat) => vec![chat.clone()],
            None => self.list_chats()?.into_iter().map(|c| c.jid).collect(),
        };
        let mut items = Vec::new();
        for chat in chats {
            for mut message in self.list_messages(&chat, None, usize::MAX)? {
                if query.tab.matches(&message.content)
                    && gallery_search_matches(self, &message, query.search.as_deref())
                {
                    message.reactions.clear();
                    items.push(message);
                }
            }
        }
        let sort = effective_sort(query);
        items.sort_by(|a, b| gallery_order(sort, a, b));
        if let Some(cursor) = &query.cursor {
            match items.iter().position(|m| m.key == *cursor) {
                Some(index) => {
                    items.drain(..=index);
                }
                None => return Ok(Vec::new()),
            }
        }
        items.truncate(query.limit);
        Ok(items)
    }

    // Menu da conversa (`crate::chat_menu`): marcas de mensagem e listas de conversas.

    /// Estrela e encaminhamento das mensagens da conversa que têm alguma marca.
    fn message_marks(&self, _chat: &str) -> Result<Vec<(MessageKey, MessageMarks)>> {
        Ok(Vec::new())
    }

    /// Vale mesmo se a mensagem ainda não chegou (a estrela do app state pode vir antes
    /// do histórico).
    fn set_message_starred(&self, _key: &MessageKey, _starred: bool) -> Result<()> {
        Ok(())
    }

    /// `None` = não encaminhada.
    fn set_message_forwarded(&self, _key: &MessageKey, _score: Option<u32>) -> Result<()> {
        Ok(())
    }

    /// Recibo de um destinatário para uma mensagem nossa. Só avança: um "entregue" que chega
    /// depois do "lida" não apaga a leitura; o horário de cada etapa é o primeiro que chegou.
    fn record_receipt(
        &self,
        _key: &MessageKey,
        _participant: &str,
        _status: MessageStatus,
        _at: i64,
    ) -> Result<()> {
        Ok(())
    }

    /// Troca a mídia da mensagem pela versão HD que chegou depois (foto/vídeo em HD do
    /// celular). Diferente de uma edição, o arquivo baixado da versão normal deixa de valer;
    /// legenda e miniatura vazias mantêm as anteriores. `false` = mensagem ausente ou não é
    /// mídia. A implementação padrão regrava pela `upsert_message` (que mantém o arquivo).
    fn upgrade_media(&self, key: &MessageKey, media: &Media) -> Result<bool> {
        let Some(mut message) = self.get_message(key)? else {
            return Ok(false);
        };
        let MessageContent::Media(old) = &message.content else {
            return Ok(false);
        };
        let mut media = media.clone();
        if media.caption.as_deref().is_none_or(str::is_empty) {
            media.caption = old.caption.clone();
        }
        if media.thumbnail.is_none() {
            media.thumbnail = old.thumbnail.clone();
        }
        message.content = MessageContent::Media(media);
        self.upsert_message(&message)?;
        Ok(true)
    }

    /// Grava a prévia de link da mensagem. Regravar (ex.: o histórico chega de novo) mantém a
    /// imagem grande já baixada.
    fn set_link_preview(&self, _key: &MessageKey, _preview: &LinkPreview) -> Result<()> {
        Ok(())
    }

    /// Prévias de link das mensagens da conversa, por (id, from_me).
    fn link_previews(&self, _chat: &str) -> Result<Vec<(MessageKey, LinkPreview)>> {
        Ok(Vec::new())
    }

    fn link_preview(&self, _key: &MessageKey) -> Result<Option<LinkPreview>> {
        Ok(None)
    }

    /// Imagem grande da prévia baixada em `path`.
    fn set_link_preview_path(&self, _key: &MessageKey, _path: &Path) -> Result<()> {
        Ok(())
    }

    /// Fixa a mensagem no topo da conversa até `expires_at` (segundos Unix), ou desafixa com
    /// `None`.
    fn set_pin(&self, _key: &MessageKey, _pinned_at: i64, _expires_at: Option<i64>) -> Result<()> {
        Ok(())
    }

    /// Mensagens fixadas que ainda valem em `now`, da mais recente para a mais antiga, com o
    /// prazo de cada uma.
    fn pinned_messages(&self, _chat: &str, _now: i64) -> Result<Vec<(MessageKey, i64)>> {
        Ok(Vec::new())
    }

    // Mídia em disco, organizada por pastas (`emberzap-wa`, módulo `storage`).

    /// Comunidade do grupo (o jid do grupo pai); `None` = grupo comum.
    fn set_chat_community(&self, _chat: &str, _community: Option<&str>) -> Result<()> {
        Ok(())
    }

    /// Grupos que fazem parte de uma comunidade.
    fn community_chats(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// SHA-256 (hex) do arquivo baixado da mensagem.
    fn set_media_sha256(&self, _key: &MessageKey, _sha: &str) -> Result<()> {
        Ok(())
    }

    /// Um arquivo já baixado com esse SHA-256 (a mesma mídia veio em outra conversa).
    fn media_by_sha256(&self, _sha: &str) -> Result<Option<PathBuf>> {
        Ok(None)
    }

    /// Todos os arquivos que o banco usa: mídia das mensagens, dos status e das prévias de link.
    fn media_paths(&self) -> Result<Vec<PathBuf>> {
        Ok(Vec::new())
    }

    /// Mensagens com arquivo baixado (de `chat`, ou de todas): chave, tipo e caminho.
    fn downloaded_media(
        &self,
        _chat: Option<&str>,
    ) -> Result<Vec<(MessageKey, MediaKind, PathBuf)>> {
        Ok(Vec::new())
    }

    /// Esquece o arquivo baixado da mensagem; a mídia pode ser baixada de novo.
    fn clear_media_path(&self, _key: &MessageKey) -> Result<()> {
        Ok(())
    }

    /// O arquivo mudou de lugar: troca `from` por `to` onde o banco usa esse caminho.
    fn move_media_path(&self, _from: &Path, _to: &Path) -> Result<usize> {
        Ok(0)
    }

    /// Status salvos pelo usuário, de qualquer data, em ordem cronológica.
    fn saved_statuses(&self) -> Result<Vec<StatusItem>> {
        Ok(Vec::new())
    }

    fn set_status_saved(&self, _key: &MessageKey, _saved: bool) -> Result<()> {
        Ok(())
    }

    fn status_saved(&self, _key: &MessageKey) -> Result<bool> {
        Ok(false)
    }

    /// Recibos gravados da mensagem, um por destinatário.
    fn message_receipts(&self, _key: &MessageKey) -> Result<Vec<MessageReceipt>> {
        Ok(Vec::new())
    }

    /// Mensagens favoritadas (de uma conversa ou de todas), da mais recente para a mais
    /// antiga, sem reações.
    fn list_starred(&self, _chat: Option<&str>) -> Result<Vec<Message>> {
        Ok(Vec::new())
    }

    /// Insere ou substitui a lista pelo `id`.
    fn upsert_chat_list(&self, _record: &ChatListRecord) -> Result<()> {
        Ok(())
    }

    /// Todas as listas gravadas, inclusive as apagadas, por id.
    fn list_chat_lists(&self) -> Result<Vec<ChatListRecord>> {
        Ok(Vec::new())
    }

    fn set_chat_in_list(&self, _list_id: &str, _chat: &str, _in_list: bool) -> Result<()> {
        Ok(())
    }

    /// Pares (lista, conversa).
    fn chat_list_members(&self) -> Result<Vec<(String, String)>> {
        Ok(Vec::new())
    }

    // Miniaturas e painel de figurinhas/GIFs (`crate::media_ops`).

    /// Grava a miniatura (JPEG ou PNG pequeno) de uma mensagem com mídia que veio sem ela.
    /// Mensagem inexistente ou sem mídia não é erro.
    fn set_media_thumbnail(&self, _key: &MessageKey, _thumbnail: &[u8]) -> Result<()> {
        Ok(())
    }

    /// Até `limit` mensagens com mídia do tipo `kind`, de todas as conversas, da mais recente
    /// para a mais antiga, sem reações. A implementação padrão lê as conversas inteiras.
    fn list_media_by_kind(
        &self,
        kind: crate::model::MediaKind,
        limit: usize,
    ) -> Result<Vec<Message>> {
        let mut items = Vec::new();
        for chat in self.list_chats()? {
            for mut message in self.list_messages(&chat.jid, None, usize::MAX)? {
                if matches!(&message.content, MessageContent::Media(m) if m.kind == kind) {
                    message.reactions.clear();
                    items.push(message);
                }
            }
        }
        items.sort_by(|a, b| gallery_order(GallerySort::Newest, a, b));
        items.truncate(limit);
        Ok(items)
    }

    /// Melhor nome disponível para exibir um JID.
    fn display_name(&self, jid: &str) -> String {
        if let Ok(Some(chat)) = self.get_chat(jid)
            && chat.kind != ChatKind::Direct
            && let Some(name) = chat.name
        {
            return name;
        }
        if let Ok(Some(contact)) = self.get_contact(jid)
            && let Some(name) = contact.name.or(contact.push_name)
        {
            return name;
        }
        if let Ok(Some(Chat {
            name: Some(name), ..
        })) = self.get_chat(jid)
        {
            return name;
        }
        // Grupo e canal sem nome: o número deles não é telefone, não vale mostrar "+1203…".
        match ChatKind::from_jid(jid) {
            ChatKind::Group => "Grupo".to_owned(),
            ChatKind::Newsletter => "Canal".to_owned(),
            _ => format!("+{}", jid_user(jid)),
        }
    }
}

/// `Largest` só faz sentido para arquivos.
pub fn effective_sort(query: &GalleryQuery) -> GallerySort {
    match (query.tab, query.sort) {
        (GalleryTab::Links, GallerySort::Largest) => GallerySort::Newest,
        (_, sort) => sort,
    }
}

/// Ordem total da galeria: o critério pedido e, para desempatar, (timestamp, chat, id,
/// from_me) — a mesma que o SQLite usa, para a paginação por cursor não pular nem repetir.
pub fn gallery_order(sort: GallerySort, a: &Message, b: &Message) -> std::cmp::Ordering {
    let tie = |m: &Message| {
        (
            m.timestamp,
            m.key.chat.clone(),
            m.key.id.clone(),
            m.key.from_me,
        )
    };
    let size = |m: &Message| match &m.content {
        MessageContent::Media(media) => media.size.unwrap_or(0),
        _ => 0,
    };
    match sort {
        GallerySort::Newest => tie(b).cmp(&tie(a)),
        GallerySort::Oldest => tie(a).cmp(&tie(b)),
        GallerySort::Largest => (size(b), tie(b)).cmp(&(size(a), tie(a))),
    }
}

/// Busca da galeria: legenda, nome do arquivo, texto do link ou nome de quem enviou, sem
/// diferenciar maiúsculas de minúsculas.
fn gallery_search_matches<S: ChatStore + ?Sized>(
    store: &S,
    message: &Message,
    search: Option<&str>,
) -> bool {
    let Some(needle) = search.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let needle = needle.to_lowercase();
    let has = |text: &str| text.to_lowercase().contains(&needle);
    let in_content = match &message.content {
        MessageContent::Media(media) => {
            media.caption.as_deref().is_some_and(has) || media.file_name.as_deref().is_some_and(has)
        }
        MessageContent::Text(text) => has(text) || first_url(text).is_some_and(has),
        _ => false,
    };
    in_content
        || message.sender_name.as_deref().is_some_and(has)
        || store
            .get_contact(&message.sender)
            .ok()
            .flatten()
            .is_some_and(|c| {
                c.name.as_deref().is_some_and(has) || c.push_name.as_deref().is_some_and(has)
            })
}
