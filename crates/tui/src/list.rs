//! Estado da lista de conversas: linhas já resolvidas, filtro e seleção.

use emberzap_core::{Chat, ChatKind, Jid, jid_user};

use crate::text::fold;

#[derive(Clone, Debug, PartialEq)]
pub struct ChatRow {
    pub jid: Jid,
    pub kind: ChatKind,
    pub name: String,
    pub preview: String,
    pub last_ts: i64,
    pub unread: u32,
    pub pinned: bool,
    pub muted: bool,
}

impl ChatRow {
    pub fn new(chat: &Chat, name: String, now: i64) -> Self {
        Self {
            jid: chat.jid.clone(),
            kind: chat.kind,
            name,
            preview: chat.last_preview.clone().unwrap_or_default(),
            last_ts: chat.last_ts,
            unread: chat.unread,
            pinned: chat.pinned,
            muted: chat.muted_until.is_some_and(|until| until > now),
        }
    }

    fn matches(&self, folded_query: &str) -> bool {
        folded_query.is_empty()
            || fold(&self.name).contains(folded_query)
            || jid_user(&self.jid).contains(folded_query)
    }
}

#[derive(Debug, Default)]
pub struct ChatList {
    rows: Vec<ChatRow>,
    filter: String,
    /// Índices em `rows` que passam no filtro, na ordem de exibição.
    visible: Vec<usize>,
    /// Posição dentro de `visible`.
    selected: usize,
}

impl ChatList {
    /// Troca as linhas mantendo selecionada a mesma conversa, se ela continuar visível.
    pub fn set_rows(&mut self, rows: Vec<ChatRow>) {
        let keep = self.selected_jid().map(str::to_owned);
        self.rows = rows;
        self.refilter(keep.as_deref());
    }

    pub fn filter(&self) -> &str {
        &self.filter
    }

    pub fn set_filter(&mut self, filter: String) {
        let keep = self.selected_jid().map(str::to_owned);
        self.filter = filter;
        self.refilter(keep.as_deref());
    }

    fn refilter(&mut self, keep: Option<&str>) {
        let query = fold(self.filter.trim());
        self.visible = (0..self.rows.len())
            .filter(|&i| self.rows[i].matches(&query))
            .collect();
        self.selected = keep
            .and_then(|jid| self.visible.iter().position(|&i| self.rows[i].jid == jid))
            .unwrap_or(0);
    }

    pub fn visible(&self) -> impl Iterator<Item = &ChatRow> {
        self.visible.iter().map(|&i| &self.rows[i])
    }

    pub fn visible_len(&self) -> usize {
        self.visible.len()
    }

    pub fn total_len(&self) -> usize {
        self.rows.len()
    }

    pub fn selected_index(&self) -> Option<usize> {
        (!self.visible.is_empty()).then_some(self.selected)
    }

    pub fn selected(&self) -> Option<&ChatRow> {
        self.visible.get(self.selected).map(|&i| &self.rows[i])
    }

    pub fn selected_jid(&self) -> Option<&str> {
        self.selected().map(|row| row.jid.as_str())
    }

    pub fn get(&self, jid: &str) -> Option<&ChatRow> {
        self.rows.iter().find(|row| row.jid == jid)
    }

    pub fn select_jid(&mut self, jid: &str) {
        if let Some(pos) = self.visible.iter().position(|&i| self.rows[i].jid == jid) {
            self.selected = pos;
        }
    }

    pub fn move_by(&mut self, delta: isize) {
        if self.visible.is_empty() {
            return;
        }
        let last = self.visible.len() - 1;
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }

    pub fn first(&mut self) {
        self.selected = 0;
    }

    pub fn last(&mut self) {
        self.selected = self.visible.len().saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(jid: &str, name: &str) -> ChatRow {
        ChatRow {
            jid: jid.into(),
            kind: ChatKind::from_jid(jid),
            name: name.into(),
            preview: String::new(),
            last_ts: 0,
            unread: 0,
            pinned: false,
            muted: false,
        }
    }

    fn sample() -> Vec<ChatRow> {
        vec![
            row("1@s.whatsapp.net", "João Silva"),
            row("2@g.us", "Família"),
            row("5511987654321@s.whatsapp.net", "+5511987654321"),
        ]
    }

    #[test]
    fn filter_ignores_case_and_accents() {
        let mut list = ChatList::default();
        list.set_rows(sample());
        list.set_filter("joao".into());
        assert_eq!(list.visible_len(), 1);
        assert_eq!(list.selected_jid(), Some("1@s.whatsapp.net"));
        list.set_filter("FAMI".into());
        assert_eq!(list.selected().map(|r| r.name.as_str()), Some("Família"));
        list.set_filter("98765".into());
        assert_eq!(list.visible_len(), 1, "busca pelo número");
        list.set_filter("zzz".into());
        assert_eq!(list.selected_index(), None);
        list.set_filter(String::new());
        assert_eq!(list.visible_len(), 3);
    }

    #[test]
    fn selection_follows_chat_across_reorder() {
        let mut list = ChatList::default();
        list.set_rows(sample());
        list.move_by(1);
        assert_eq!(list.selected_jid(), Some("2@g.us"));
        let mut reordered = sample();
        reordered.reverse();
        list.set_rows(reordered);
        assert_eq!(list.selected_jid(), Some("2@g.us"));
        assert_eq!(list.selected_index(), Some(1));
    }

    #[test]
    fn movement_is_clamped() {
        let mut list = ChatList::default();
        list.set_rows(sample());
        list.move_by(-5);
        assert_eq!(list.selected_index(), Some(0));
        list.move_by(10);
        assert_eq!(list.selected_index(), Some(2));
        list.first();
        assert_eq!(list.selected_index(), Some(0));
        list.last();
        assert_eq!(list.selected_index(), Some(2));
    }
}
