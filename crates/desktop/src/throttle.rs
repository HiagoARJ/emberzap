//! Agrupamento de notificações por conversa.
//!
//! No máximo uma notificação por conversa a cada `window`; o que chegar nesse
//! intervalo fica pendente e só a mais recente é mostrada quando a janela vence.

#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::HashMap;
use std::time::{Duration, Instant};

use emberzap_core::Notification;

struct Slot {
    last_shown: Instant,
    pending: Option<Notification>,
}

pub(crate) struct Coalescer {
    window: Duration,
    chats: HashMap<String, Slot>,
}

impl Coalescer {
    pub(crate) fn new(window: Duration) -> Self {
        Self {
            window,
            chats: HashMap::new(),
        }
    }

    /// Devolve a notificação se ela deve ser mostrada agora; senão a guarda como pendente.
    pub(crate) fn push(
        &mut self,
        notification: Notification,
        now: Instant,
    ) -> Option<Notification> {
        match self.chats.get_mut(&notification.chat) {
            Some(slot) if now.saturating_duration_since(slot.last_shown) < self.window => {
                slot.pending = Some(notification);
                None
            }
            Some(slot) => {
                slot.last_shown = now;
                slot.pending = None;
                Some(notification)
            }
            None => {
                self.chats.insert(
                    notification.chat.clone(),
                    Slot {
                        last_shown: now,
                        pending: None,
                    },
                );
                Some(notification)
            }
        }
    }

    /// Retira as pendentes cuja janela já venceu e esquece conversas ociosas.
    pub(crate) fn take_due(&mut self, now: Instant) -> Vec<Notification> {
        let window = self.window;
        let mut due = Vec::new();
        self.chats.retain(|_, slot| {
            let expired = now.saturating_duration_since(slot.last_shown) >= window;
            if !expired {
                return true;
            }
            match slot.pending.take() {
                Some(notification) => {
                    due.push(notification);
                    slot.last_shown = now;
                    true
                }
                None => false,
            }
        });
        due
    }

    pub(crate) fn next_deadline(&self) -> Option<Instant> {
        self.chats
            .values()
            .filter(|slot| slot.pending.is_some())
            .map(|slot| slot.last_shown + self.window)
            .min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(chat: &str, body: &str) -> Notification {
        Notification {
            chat: chat.to_owned(),
            title: chat.to_owned(),
            body: body.to_owned(),
        }
    }

    #[test]
    fn first_message_shows_immediately_then_coalesces() {
        let window = Duration::from_secs(3);
        let mut c = Coalescer::new(window);
        let t0 = Instant::now();

        assert_eq!(c.push(note("a", "1"), t0).map(|n| n.body), Some("1".into()));
        assert!(
            c.push(note("a", "2"), t0 + Duration::from_secs(1))
                .is_none()
        );
        assert!(
            c.push(note("a", "3"), t0 + Duration::from_secs(2))
                .is_none()
        );
        // Outra conversa não é afetada.
        assert!(
            c.push(note("b", "x"), t0 + Duration::from_secs(2))
                .is_some()
        );

        assert_eq!(c.next_deadline(), Some(t0 + window));
        assert!(c.take_due(t0 + Duration::from_millis(2999)).is_empty());

        let due = c.take_due(t0 + window);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].body, "3");
        assert_eq!(c.next_deadline(), None);

        // A pendente mostrada reinicia a janela.
        assert!(
            c.push(note("a", "4"), t0 + Duration::from_secs(4))
                .is_none()
        );
        assert_eq!(c.next_deadline(), Some(t0 + window * 2));
    }

    #[test]
    fn idle_chats_are_forgotten() {
        let mut c = Coalescer::new(Duration::from_secs(3));
        let t0 = Instant::now();
        c.push(note("a", "1"), t0);
        assert!(c.take_due(t0 + Duration::from_secs(10)).is_empty());
        assert!(c.chats.is_empty());
        assert!(
            c.push(note("a", "2"), t0 + Duration::from_secs(11))
                .is_some()
        );
    }
}
