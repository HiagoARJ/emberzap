//! Ligações: o histórico (gravado no [`ChatStore`](crate::ChatStore)) e a ligação em
//! andamento, que é passageira e vai inteira no [`Event::Call`](crate::Event::Call).
//!
//! Só existe uma ligação em andamento por vez. A máquina de estados fica aqui para o backend
//! real e o de demonstração darem os mesmos motivos e o mesmo registro no histórico:
//!
//! ```text
//! recebida:  ringing ──aceitar──▶ connecting ──mídia──▶ active ──▶ ended
//! feita:     calling ──atendeu──▶ connecting ──mídia──▶ active ──▶ ended
//! ```
//!
//! Qualquer estado pode ir para `ended`; `ended` é final.

use crate::bridge::Reply;
use crate::model::Jid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallDirection {
    Incoming,
    Outgoing,
}

/// Como a ligação terminou, do ponto de vista desta conta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallOutcome {
    /// Atendida (por este aparelho, ou pela outra pessoa numa ligação feita).
    Answered,
    /// Recebida e não atendida.
    Missed,
    /// Recusada: por esta conta (recebida) ou pela outra pessoa (feita).
    Declined,
    /// Feita e não atendida (sem resposta, ocupado ou cancelada).
    Unanswered,
    /// Recebida e atendida em outro aparelho da conta.
    Elsewhere,
}

/// Uma ligação no histórico. `id` é o call-id do protocolo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallRecord {
    pub id: String,
    pub peer: Jid,
    pub video: bool,
    pub direction: CallDirection,
    pub outcome: CallOutcome,
    /// Unix em segundos de quando começou a tocar.
    pub timestamp: i64,
    /// Só para ligações atendidas.
    pub duration_secs: Option<u32>,
}

/// Linha da lista de ligações: a mais recente de uma sequência de ligações seguidas do mesmo
/// contato, tipo (voz/vídeo), direção e resultado, e quantas são.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallLogEntry {
    pub latest: CallRecord,
    pub count: u32,
}

/// Ligações seguidas só se juntam dentro deste intervalo (contado a partir da mais recente),
/// para "3 ligações perdidas" não somar a semana inteira.
pub const CALL_GROUP_WINDOW_SECS: i64 = 24 * 60 * 60;

/// Agrupa o histórico (mais recente primeiro, como [`ChatStore::list_calls`] devolve).
///
/// [`ChatStore::list_calls`]: crate::ChatStore::list_calls
pub fn group_call_log(records: impl IntoIterator<Item = CallRecord>) -> Vec<CallLogEntry> {
    let mut out: Vec<CallLogEntry> = Vec::new();
    for record in records {
        if let Some(last) = out.last_mut()
            && same_group(&last.latest, &record)
        {
            last.count += 1;
            continue;
        }
        out.push(CallLogEntry {
            latest: record,
            count: 1,
        });
    }
    out
}

fn same_group(latest: &CallRecord, older: &CallRecord) -> bool {
    latest.peer == older.peer
        && latest.video == older.video
        && latest.direction == older.direction
        && latest.outcome == older.outcome
        && latest.timestamp - older.timestamp <= CALL_GROUP_WINDOW_SECS
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallState {
    /// Recebida, tocando.
    Ringing,
    /// Feita, chamando a outra pessoa.
    Calling,
    /// Atendida; a mídia ainda está conectando.
    Connecting,
    Active,
    Ended,
}

/// Por que a ligação terminou; vira o [`CallOutcome`] e o motivo mostrado na tela.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndCause {
    /// Este aparelho desligou, cancelou ou recusou.
    Local,
    /// A outra pessoa desligou (ou desistiu de chamar).
    Remote,
    /// A outra pessoa recusou a ligação feita por esta conta.
    Declined,
    /// Ninguém atendeu a tempo.
    Timeout,
    /// A outra pessoa estava em outra ligação.
    Busy,
    /// Atendida em outro aparelho desta conta.
    AcceptedElsewhere,
    /// Recusada em outro aparelho desta conta.
    RejectedElsewhere,
    /// Erro de sinalização ou de mídia (texto curto, sem conteúdo da conversa).
    Failed(String),
}

/// A ligação em andamento.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveCall {
    pub id: String,
    pub peer: Jid,
    pub direction: CallDirection,
    pub video: bool,
    pub state: CallState,
    /// Unix em segundos de quando começou a tocar (vai para o histórico).
    pub created_at: i64,
    /// Unix em segundos de quando ficou `Active`.
    pub started_at: Option<i64>,
    pub muted: bool,
    /// Motivo em pt-BR quando `Ended` (ex.: "Recusada", "Sem resposta").
    pub end_reason: Option<String>,
}

impl ActiveCall {
    pub fn incoming(id: impl Into<String>, peer: impl Into<Jid>, video: bool, now: i64) -> Self {
        Self::new(
            id,
            peer,
            CallDirection::Incoming,
            video,
            CallState::Ringing,
            now,
        )
    }

    pub fn outgoing(id: impl Into<String>, peer: impl Into<Jid>, now: i64) -> Self {
        Self::new(
            id,
            peer,
            CallDirection::Outgoing,
            false,
            CallState::Calling,
            now,
        )
    }

    fn new(
        id: impl Into<String>,
        peer: impl Into<Jid>,
        direction: CallDirection,
        video: bool,
        state: CallState,
        now: i64,
    ) -> Self {
        Self {
            id: id.into(),
            peer: peer.into(),
            direction,
            video,
            state,
            created_at: now,
            started_at: None,
            muted: false,
            end_reason: None,
        }
    }

    pub fn is_ended(&self) -> bool {
        self.state == CallState::Ended
    }

    /// Atendida (recebida: este aparelho aceitou; feita: a outra pessoa atendeu). `true` se mudou.
    pub fn connecting(&mut self) -> bool {
        match self.state {
            CallState::Ringing | CallState::Calling => {
                self.state = CallState::Connecting;
                true
            }
            _ => false,
        }
    }

    /// Mídia conectada. `true` se mudou.
    pub fn activate(&mut self, now: i64) -> bool {
        match self.state {
            CallState::Ringing | CallState::Calling | CallState::Connecting => {
                self.state = CallState::Active;
                self.started_at = Some(now);
                true
            }
            CallState::Active | CallState::Ended => false,
        }
    }

    /// Encerra e devolve o registro do histórico; `None` se já tinha terminado.
    pub fn end(&mut self, cause: EndCause, now: i64) -> Option<CallRecord> {
        if self.is_ended() {
            return None;
        }
        let answered = self.started_at.is_some();
        let (outcome, reason) = ending(self.direction, answered, &cause);
        self.state = CallState::Ended;
        self.end_reason = Some(reason);
        Some(CallRecord {
            id: self.id.clone(),
            peer: self.peer.clone(),
            video: self.video,
            direction: self.direction,
            outcome,
            timestamp: self.created_at,
            duration_secs: self
                .started_at
                .map(|start| u32::try_from((now - start).max(0)).unwrap_or(u32::MAX)),
        })
    }
}

fn ending(direction: CallDirection, answered: bool, cause: &EndCause) -> (CallOutcome, String) {
    use CallOutcome as O;
    if answered {
        let reason = match cause {
            EndCause::Failed(_) => "A ligação caiu",
            _ => "Ligação encerrada",
        };
        return (O::Answered, reason.to_owned());
    }
    let (outcome, reason) = match (direction, cause) {
        (CallDirection::Incoming, EndCause::Local) => (O::Declined, "Recusada"),
        (CallDirection::Incoming, EndCause::AcceptedElsewhere) => {
            (O::Elsewhere, "Atendida em outro aparelho")
        }
        (CallDirection::Incoming, EndCause::RejectedElsewhere) => {
            (O::Declined, "Recusada em outro aparelho")
        }
        (CallDirection::Incoming, EndCause::Failed(error)) => {
            return (O::Missed, format!("Não deu para atender: {error}"));
        }
        (CallDirection::Incoming, _) => (O::Missed, "Ligação perdida"),
        (CallDirection::Outgoing, EndCause::Local) => (O::Unanswered, "Cancelada"),
        (CallDirection::Outgoing, EndCause::Declined) => (O::Declined, "Recusada"),
        (CallDirection::Outgoing, EndCause::Busy) => (O::Unanswered, "Ocupado"),
        (CallDirection::Outgoing, EndCause::Failed(error)) => {
            return (O::Unanswered, format!("Não deu para ligar: {error}"));
        }
        (CallDirection::Outgoing, _) => (O::Unanswered, "Sem resposta"),
    };
    (outcome, reason.to_owned())
}

/// Microfone e saída escolhidos nas configurações (`AudioDevice.id`; `None` = padrão).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallDevices {
    pub input: Option<String>,
    pub output: Option<String>,
}

/// Comandos de ligação; todos respondem quando a ação foi aceita (ou com o erro para mostrar).
#[derive(Clone, Debug)]
pub enum CallCommand {
    /// Liga (só voz, conversa direta).
    Start {
        peer: Jid,
        devices: CallDevices,
        reply: Reply<()>,
    },
    Accept {
        id: String,
        devices: CallDevices,
        reply: Reply<()>,
    },
    Reject {
        id: String,
        reply: Reply<()>,
    },
    /// Desliga a ligação ativa, cancela a que está chamando ou recusa a que está tocando.
    End {
        id: String,
        reply: Reply<()>,
    },
    SetMuted {
        id: String,
        muted: bool,
        reply: Reply<()>,
    },
    /// O microfone ou a saída mudou nas configurações: aplica na ligação em andamento (se
    /// houver) sem derrubá-la.
    SetDevices {
        devices: CallDevices,
        reply: Reply<()>,
    },
}

impl CallCommand {
    pub fn reply(&self) -> &Reply<()> {
        match self {
            Self::Start { reply, .. }
            | Self::Accept { reply, .. }
            | Self::Reject { reply, .. }
            | Self::End { reply, .. }
            | Self::SetMuted { reply, .. }
            | Self::SetDevices { reply, .. } => reply,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(peer: &str, outcome: CallOutcome, ts: i64) -> CallRecord {
        CallRecord {
            id: format!("{peer}-{ts}"),
            peer: peer.to_owned(),
            video: false,
            direction: CallDirection::Incoming,
            outcome,
            timestamp: ts,
            duration_secs: None,
        }
    }

    #[test]
    fn consecutive_calls_are_grouped() {
        let entries = group_call_log([
            record("a", CallOutcome::Missed, 1000),
            record("a", CallOutcome::Missed, 900),
            record("a", CallOutcome::Missed, 800),
            record("b", CallOutcome::Missed, 700),
            record("a", CallOutcome::Missed, 600),
            record("a", CallOutcome::Answered, 500),
        ]);
        let shape: Vec<(&str, i64, u32)> = entries
            .iter()
            .map(|e| (e.latest.peer.as_str(), e.latest.timestamp, e.count))
            .collect();
        // Uma ligação de outra pessoa ou com outro resultado quebra a sequência.
        assert_eq!(
            shape,
            [("a", 1000, 3), ("b", 700, 1), ("a", 600, 1), ("a", 500, 1)]
        );
        assert_eq!(entries[0].latest.id, "a-1000");
    }

    #[test]
    fn grouping_respects_type_direction_and_window() {
        let mut video = record("a", CallOutcome::Missed, 990);
        video.video = true;
        let mut outgoing = record("a", CallOutcome::Missed, 980);
        outgoing.direction = CallDirection::Outgoing;
        let entries = group_call_log([
            record("a", CallOutcome::Missed, 1000),
            video,
            outgoing,
            record("a", CallOutcome::Missed, 970),
            record("a", CallOutcome::Missed, 970 - CALL_GROUP_WINDOW_SECS - 100),
        ]);
        let counts: Vec<u32> = entries.iter().map(|e| e.count).collect();
        assert_eq!(counts, [1, 1, 1, 1, 1]);
        assert!(group_call_log(Vec::new()).is_empty());
    }

    #[test]
    fn incoming_call_answered_and_hung_up() {
        let mut call = ActiveCall::incoming("C1", "5511@s.whatsapp.net", false, 100);
        assert_eq!(call.state, CallState::Ringing);
        assert!(call.connecting());
        assert!(!call.connecting());
        assert!(call.activate(105));
        assert!(!call.activate(106));
        assert_eq!(call.started_at, Some(105));
        let record = call.end(EndCause::Remote, 165).expect("registro");
        assert_eq!(call.state, CallState::Ended);
        assert_eq!(call.end_reason.as_deref(), Some("Ligação encerrada"));
        assert_eq!(record.outcome, CallOutcome::Answered);
        assert_eq!(record.duration_secs, Some(60));
        assert_eq!(record.timestamp, 100);
        // Final: nada muda depois de encerrada.
        assert_eq!(call.end(EndCause::Local, 200), None);
        assert!(!call.activate(200));
        assert!(!call.connecting());
    }

    #[test]
    fn unanswered_endings_have_reasons() {
        let cases = [
            (
                CallDirection::Incoming,
                EndCause::Local,
                CallOutcome::Declined,
                "Recusada",
            ),
            (
                CallDirection::Incoming,
                EndCause::Remote,
                CallOutcome::Missed,
                "Ligação perdida",
            ),
            (
                CallDirection::Incoming,
                EndCause::Timeout,
                CallOutcome::Missed,
                "Ligação perdida",
            ),
            (
                CallDirection::Incoming,
                EndCause::AcceptedElsewhere,
                CallOutcome::Elsewhere,
                "Atendida em outro aparelho",
            ),
            (
                CallDirection::Incoming,
                EndCause::RejectedElsewhere,
                CallOutcome::Declined,
                "Recusada em outro aparelho",
            ),
            (
                CallDirection::Outgoing,
                EndCause::Declined,
                CallOutcome::Declined,
                "Recusada",
            ),
            (
                CallDirection::Outgoing,
                EndCause::Timeout,
                CallOutcome::Unanswered,
                "Sem resposta",
            ),
            (
                CallDirection::Outgoing,
                EndCause::Busy,
                CallOutcome::Unanswered,
                "Ocupado",
            ),
            (
                CallDirection::Outgoing,
                EndCause::Local,
                CallOutcome::Unanswered,
                "Cancelada",
            ),
        ];
        for (direction, cause, outcome, reason) in cases {
            let mut call = match direction {
                CallDirection::Incoming => ActiveCall::incoming("C", "p", false, 10),
                CallDirection::Outgoing => ActiveCall::outgoing("C", "p", 10),
            };
            let record = call.end(cause.clone(), 50).expect("registro");
            assert_eq!(record.outcome, outcome, "{cause:?}");
            assert_eq!(record.duration_secs, None);
            assert_eq!(call.end_reason.as_deref(), Some(reason), "{cause:?}");
        }
        let mut failed = ActiveCall::outgoing("C", "p", 10);
        failed.connecting();
        assert_eq!(failed.state, CallState::Connecting);
        failed.end(EndCause::Failed("sem rede".into()), 20);
        assert_eq!(
            failed.end_reason.as_deref(),
            Some("Não deu para ligar: sem rede")
        );
        let mut dropped = ActiveCall::outgoing("C", "p", 10);
        dropped.activate(12);
        let record = dropped
            .end(EndCause::Failed("relay".into()), 20)
            .expect("registro");
        assert_eq!(record.outcome, CallOutcome::Answered);
        assert_eq!(dropped.end_reason.as_deref(), Some("A ligação caiu"));
    }
}
