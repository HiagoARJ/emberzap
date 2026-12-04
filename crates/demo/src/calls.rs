//! Ligações da demonstração: histórico fictício e uma ligação simulada, com a mesma máquina
//! de estados do backend real (`ferrozap_core::ActiveCall`), sem áudio.
//!
//! - Ao sincronizar, o histórico ganha ligações de exemplo (perdidas seguidas, atendidas,
//!   recusadas, de vídeo, atendida em outro aparelho).
//! - Um minuto depois de ficar online, um contato liga; sem resposta em 30 s vira perdida.
//! - Ligar para alguém: chama por 3 s, a pessoa atende e a ligação fica ativa até desligar.

use std::time::Duration;

use ferrozap_core::{
    ActiveCall, CallCommand, CallDirection, CallOutcome, CallRecord, CallState, ChatKind, EndCause,
    Event,
};

use super::{Action, DAY, Demo, HOUR, MIN, contact_jid, now};

const RING_FOR: Duration = Duration::from_secs(30);
const FIRST_RING: Duration = Duration::from_secs(60);
const PICK_UP: Duration = Duration::from_secs(3);
const CONNECT: Duration = Duration::from_secs(1);

#[derive(Default)]
pub(super) struct DemoCalls {
    live: Option<ActiveCall>,
    rang: bool,
    counter: u64,
}

pub(super) enum Step {
    /// Um contato liga.
    Ring,
    /// Ninguém atendeu a ligação recebida.
    GiveUp(String),
    /// A pessoa atendeu a ligação feita.
    PickUp(String),
    /// Mídia "conectada".
    Connect(String),
}

impl Demo {
    /// Histórico de exemplo; ids fixos, então sincronizar de novo não duplica.
    pub(super) fn seed_calls(&mut self) {
        let now = now();
        let entry = |n: u32,
                     peer: usize,
                     ago: i64,
                     direction: CallDirection,
                     outcome: CallOutcome,
                     video: bool,
                     duration: Option<u32>| CallRecord {
            id: format!("DEMOCALL{n:04}"),
            peer: contact_jid(peer),
            video,
            direction,
            outcome,
            timestamp: now - ago,
            duration_secs: duration,
        };
        use CallDirection::{Incoming, Outgoing};
        use CallOutcome::{Answered, Declined, Elsewhere, Missed, Unanswered};
        let records = [
            entry(1, 1, 25 * MIN, Incoming, Missed, false, None),
            entry(2, 1, 27 * MIN, Incoming, Missed, false, None),
            entry(3, 1, 31 * MIN, Incoming, Missed, false, None),
            entry(4, 2, 2 * HOUR, Outgoing, Answered, false, Some(4 * 60 + 12)),
            entry(5, 3, 5 * HOUR, Incoming, Answered, false, Some(17 * 60 + 3)),
            entry(6, 4, 9 * HOUR, Outgoing, Unanswered, false, None),
            entry(7, 5, DAY + 2 * HOUR, Incoming, Elsewhere, false, None),
            entry(8, 6, DAY + 6 * HOUR, Incoming, Missed, true, None),
            entry(9, 7, 2 * DAY, Incoming, Declined, false, None),
            entry(10, 3, 3 * DAY, Outgoing, Declined, false, None),
            entry(11, 2, 4 * DAY, Incoming, Answered, true, Some(32 * 60)),
        ];
        for record in &records {
            if let Err(err) = self.store.upsert_call(record) {
                self.report(Err(err));
                return;
            }
        }
        self.emit(Event::CallsChanged);
    }

    /// Agenda a ligação simulada (uma vez por execução).
    pub(super) fn schedule_demo_call(&mut self) {
        if !self.calls.rang {
            self.calls.rang = true;
            self.after(FIRST_RING, Action::Call(Step::Ring));
        }
    }

    fn next_call_id(&mut self) -> String {
        self.calls.counter += 1;
        format!("DEMOLIVE{:04}{:08X}", self.calls.counter, now())
    }

    fn live(&mut self, id: &str) -> Option<&mut ActiveCall> {
        self.calls.live.as_mut().filter(|call| call.id == id)
    }

    fn emit_live(&self) {
        if let Some(call) = &self.calls.live {
            self.emit(Event::Call(call.clone()));
        }
    }

    fn finish_call(&mut self, id: &str, cause: EndCause) {
        let Some(call) = self.live(id) else {
            return;
        };
        let Some(record) = call.end(cause, now()) else {
            return;
        };
        self.emit_live();
        self.calls.live = None;
        self.report(self.store.upsert_call(&record));
        self.emit(Event::CallsChanged);
    }

    pub(super) fn call_step(&mut self, step: Step) {
        match step {
            Step::Ring => {
                if self.calls.live.is_some() {
                    return;
                }
                let id = self.next_call_id();
                self.calls.live = Some(ActiveCall::incoming(
                    id.clone(),
                    contact_jid(2),
                    false,
                    now(),
                ));
                self.emit_live();
                self.after(RING_FOR, Action::Call(Step::GiveUp(id)));
            }
            Step::GiveUp(id) => {
                if self
                    .live(&id)
                    .is_some_and(|c| c.state == CallState::Ringing)
                {
                    self.finish_call(&id, EndCause::Remote);
                }
            }
            Step::PickUp(id) => {
                if self.live(&id).is_some_and(ActiveCall::connecting) {
                    self.emit_live();
                    self.after(CONNECT, Action::Call(Step::Connect(id)));
                }
            }
            Step::Connect(id) => {
                if self.live(&id).is_some_and(|c| c.activate(now())) {
                    self.emit_live();
                }
            }
        }
    }

    pub(super) fn call_command(&mut self, command: CallCommand) {
        let reply = command.reply().clone();
        let result = match command {
            CallCommand::Start { peer, .. } => self.demo_start(peer),
            CallCommand::Accept { id, .. } => match self.live(&id) {
                Some(call) if call.state == CallState::Ringing && call.video => Err(
                    "Chamadas de vídeo ainda não funcionam no EmberZap; atenda pelo celular."
                        .to_owned(),
                ),
                Some(call) if call.state == CallState::Ringing => {
                    call.connecting();
                    self.emit_live();
                    self.after(CONNECT, Action::Call(Step::Connect(id)));
                    Ok(())
                }
                _ => Err("Essa ligação já terminou.".to_owned()),
            },
            CallCommand::Reject { id, .. } | CallCommand::End { id, .. } => {
                self.finish_call(&id, EndCause::Local);
                Ok(())
            }
            CallCommand::SetMuted { id, muted, .. } => match self.live(&id) {
                Some(call) => {
                    call.muted = muted;
                    self.emit_live();
                    Ok(())
                }
                None => Err("Essa ligação já terminou.".to_owned()),
            },
            // Sem áudio na demonstração: a troca de dispositivo não tem o que reabrir.
            CallCommand::SetDevices { .. } => Ok(()),
        };
        reply.send(result);
    }

    fn demo_start(&mut self, peer: String) -> Result<(), String> {
        if ChatKind::from_jid(&peer) != ChatKind::Direct {
            return Err(
                "Ligações em grupo ainda não funcionam no EmberZap; ligue pelo celular."
                    .into(),
            );
        }
        if self.calls.live.is_some() {
            return Err("Já existe uma ligação em andamento.".into());
        }
        let id = self.next_call_id();
        self.calls.live = Some(ActiveCall::outgoing(id.clone(), peer, now()));
        self.emit_live();
        self.after(PICK_UP, Action::Call(Step::PickUp(id)));
        Ok(())
    }
}
