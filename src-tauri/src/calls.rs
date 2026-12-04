//! Ligações no app: os comandos IPC de `ui/src/lib/ipc.ts`, o espelho de `CallLogEntry` e
//! `ActiveCall` do `types.ts`, a ligação em andamento (para `active_call`) e o aviso do
//! Windows de ligação recebida.
//!
//! O histórico vem do store (`ChatStore::list_calls`, agrupado por `group_call_log`); a
//! ligação em andamento só existe nos eventos `Event::Call`, guardados aqui ao passar pelo
//! sink.

use std::sync::Mutex;
use std::time::Duration;

use emberzap_core::{
    self as core, CallCommand, CallDevices, ChatKind, Command, Reply, ReplyReceiver,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::convert::Resolver;
use crate::dto::{BackendEvent, Jid};
use crate::events::WA_EVENT;
use crate::state::{AppState, lock};
use crate::toast::{Toast, Toaster};

type Res<T> = Result<T, String>;

/// Quantas ligações a lista mostra (antes de agrupar).
const MAX_CALLS: usize = 500;
/// Atender pode levar alguns segundos (chaves da ligação, servidor de mídia).
const REPLY_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CallDirection {
    Incoming,
    Outgoing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CallOutcome {
    Answered,
    Missed,
    Declined,
    Unanswered,
    Elsewhere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ActiveCallState {
    Ringing,
    Calling,
    Connecting,
    Active,
    Ended,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CallLogEntry {
    pub id: String,
    pub peer: Jid,
    pub peer_name: String,
    pub avatar_url: Option<String>,
    pub video: bool,
    pub direction: CallDirection,
    pub outcome: CallOutcome,
    pub timestamp: i64,
    pub duration_secs: Option<u32>,
    pub count: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveCall {
    pub id: String,
    pub peer: Jid,
    pub peer_name: String,
    pub avatar_url: Option<String>,
    pub direction: CallDirection,
    pub video: bool,
    pub state: ActiveCallState,
    pub started_at: Option<i64>,
    pub muted: bool,
    pub end_reason: Option<String>,
}

/// Estado gerenciado pelo Tauri (`app.state::<CallsState>()`).
#[derive(Default)]
pub struct CallsState {
    /// Último estado da ligação em andamento; `None` sem ligação (ou depois de `Ended`).
    active: Mutex<Option<ActiveCall>>,
    /// Ligação cujo aviso já foi mostrado (cada evento `ringing` repetido não avisa de novo).
    notified: Mutex<Option<String>>,
    toaster: Mutex<Option<Toaster>>,
}

fn direction(direction: core::CallDirection) -> CallDirection {
    match direction {
        core::CallDirection::Incoming => CallDirection::Incoming,
        core::CallDirection::Outgoing => CallDirection::Outgoing,
    }
}

fn outcome(outcome: core::CallOutcome) -> CallOutcome {
    match outcome {
        core::CallOutcome::Answered => CallOutcome::Answered,
        core::CallOutcome::Missed => CallOutcome::Missed,
        core::CallOutcome::Declined => CallOutcome::Declined,
        core::CallOutcome::Unanswered => CallOutcome::Unanswered,
        core::CallOutcome::Elsewhere => CallOutcome::Elsewhere,
    }
}

fn call_state(state: core::CallState) -> ActiveCallState {
    match state {
        core::CallState::Ringing => ActiveCallState::Ringing,
        core::CallState::Calling => ActiveCallState::Calling,
        core::CallState::Connecting => ActiveCallState::Connecting,
        core::CallState::Active => ActiveCallState::Active,
        core::CallState::Ended => ActiveCallState::Ended,
    }
}

/// Nome e foto de quem está do outro lado.
fn peer_info(resolver: &Resolver<'_>, state: &AppState, jid: &str) -> (String, Option<String>) {
    let contact = state
        .store
        .get_contact(jid)
        .ok()
        .flatten()
        .unwrap_or_else(|| core::Contact {
            jid: jid.to_owned(),
            name: None,
            push_name: None,
            avatar_path: None,
        });
    let contact = resolver.contact(contact);
    (contact.display_name, contact.avatar_url)
}

fn log_entry(resolver: &Resolver<'_>, state: &AppState, entry: core::CallLogEntry) -> CallLogEntry {
    let record = entry.latest;
    let (peer_name, avatar_url) = peer_info(resolver, state, &record.peer);
    CallLogEntry {
        id: record.id,
        peer: record.peer,
        peer_name,
        avatar_url,
        video: record.video,
        direction: direction(record.direction),
        outcome: outcome(record.outcome),
        timestamp: record.timestamp,
        duration_secs: record.duration_secs,
        count: entry.count,
    }
}

/// Chamado pelo sink a cada `Event::Call`: converte, guarda para `active_call` e avisa o
/// Windows quando uma ligação começa a tocar.
pub fn on_event(app: &AppHandle, call: core::ActiveCall) -> ActiveCall {
    let state = app.state::<AppState>();
    let calls = app.state::<CallsState>();
    // Nome e foto: o mesmo para todos os eventos da ligação, lidos uma vez.
    let known = lock(&calls.active)
        .as_ref()
        .filter(|active| active.id == call.id)
        .map(|active| (active.peer_name.clone(), active.avatar_url.clone()));
    let (peer_name, avatar_url) = known.unwrap_or_else(|| {
        let resolver = Resolver::new(app, &state);
        peer_info(&resolver, &state, &call.peer)
    });
    let out = ActiveCall {
        id: call.id,
        peer: call.peer,
        peer_name,
        avatar_url,
        direction: direction(call.direction),
        video: call.video,
        state: call_state(call.state),
        started_at: call.started_at,
        muted: call.muted,
        end_reason: call.end_reason,
    };
    *lock(&calls.active) = (out.state != ActiveCallState::Ended).then(|| out.clone());
    if out.state == ActiveCallState::Ringing && out.direction == CallDirection::Incoming {
        let previous = lock(&calls.notified).replace(out.id.clone());
        let first = previous.as_deref() != Some(out.id.as_str());
        if first {
            notify_incoming(app, &state, &calls, &out);
        }
    }
    out
}

fn notify_incoming(app: &AppHandle, state: &AppState, calls: &CallsState, call: &ActiveCall) {
    let settings = state.settings();
    if !settings.notifications {
        return;
    }
    let kind = if call.video { "vídeo" } else { "voz" };
    let toast = Toast {
        chat: call.peer.clone(),
        title: format!("Ligação de {kind} de {}", call.peer_name),
        body: "Abra o EmberZap para atender ou recusar.".to_owned(),
        image: crate::toast_avatar::for_chat(state, &call.peer, emberzap_core::ChatKind::Direct),
    };
    lock(&calls.toaster)
        .get_or_insert_with(|| Toaster::spawn(app.clone()))
        .show(toast);
    if settings.message_sound {
        let device = settings.output_device;
        // Tocar bloqueia até o fim do som; o sink roda nas threads do backend.
        let _ = std::thread::Builder::new()
            .name("emberzap-ring".into())
            .spawn(move || {
                if let Err(e) =
                    emberzap_media::play_tone(device.as_deref(), emberzap_media::Tone::Message)
                {
                    log::debug!("som da ligação não tocou: {e:#}");
                }
            });
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Res<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|err| format!("Tarefa interrompida: {err}"))?
}

async fn ask(app: &AppHandle, command: impl FnOnce(Reply<()>) -> CallCommand) -> Res<()> {
    let (reply, rx): (Reply<()>, ReplyReceiver<()>) = Reply::channel();
    app.state::<AppState>()
        .send(Command::Call(command(reply)))?;
    match tokio::time::timeout(REPLY_TIMEOUT, rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("O backend do WhatsApp não respondeu (sem conexão?).".into()),
        Err(_) => Err("O WhatsApp demorou demais para responder. Tente de novo.".into()),
    }
}

fn devices(state: &AppState) -> CallDevices {
    let settings = state.settings();
    CallDevices {
        input: settings.input_device,
        output: settings.output_device,
    }
}

/// `set_settings` trocou o microfone ou a saída (o menu da janela de ligação grava por lá):
/// a ligação em andamento passa a usá-los. Sem ligação não há o que reabrir; a próxima já
/// abre com os novos. Não espera resposta: a troca é na thread de áudio.
pub fn devices_changed(app: &AppHandle, settings: &crate::dto::Settings) {
    if lock(&app.state::<CallsState>().active).is_none() {
        return;
    }
    let (reply, _ignored) = Reply::channel();
    let command = Command::Call(CallCommand::SetDevices {
        devices: CallDevices {
            input: settings.input_device.clone(),
            output: settings.output_device.clone(),
        },
        reply,
    });
    if let Err(e) = app.state::<AppState>().send(command) {
        log::warn!("troca de dispositivo na ligação não enviada: {e}");
    }
}

// ───────────────────────────── Comandos ─────────────────────────────

#[tauri::command]
pub async fn list_calls(app: AppHandle) -> Res<Vec<CallLogEntry>> {
    blocking(move || {
        let state = app.state::<AppState>();
        let records = state
            .store
            .list_calls(MAX_CALLS)
            .map_err(|e| format!("{e:#}"))?;
        let contacts = state.store.list_contacts().map_err(|e| format!("{e:#}"))?;
        let resolver = Resolver::with_contacts(&app, &state, contacts);
        let entries: Vec<CallLogEntry> = core::group_call_log(records)
            .into_iter()
            .map(|entry| log_entry(&resolver, &state, entry))
            .collect();
        log::debug!("list_calls: {} linhas", entries.len());
        Ok(entries)
    })
    .await
}

#[tauri::command]
pub fn active_call(calls: State<'_, CallsState>) -> Option<ActiveCall> {
    lock(&calls.active).clone()
}

#[tauri::command]
pub async fn start_call(app: AppHandle, jid: String) -> Res<()> {
    match ChatKind::from_jid(&jid) {
        ChatKind::Direct => {}
        ChatKind::Group => {
            return Err(
                "Ligações em grupo ainda não funcionam no EmberZap; ligue pelo celular."
                    .into(),
            );
        }
        ChatKind::Newsletter | ChatKind::Broadcast => {
            return Err("Não dá para ligar para um canal ou lista de transmissão.".into());
        }
    }
    let devices = devices(&app.state::<AppState>());
    ask(&app, |reply| CallCommand::Start {
        peer: jid,
        devices,
        reply,
    })
    .await
}

#[tauri::command]
pub async fn accept_call(app: AppHandle, id: String) -> Res<()> {
    let devices = devices(&app.state::<AppState>());
    ask(&app, |reply| CallCommand::Accept { id, devices, reply }).await
}

#[tauri::command]
pub async fn reject_call(app: AppHandle, id: String) -> Res<()> {
    ask(&app, |reply| CallCommand::Reject { id, reply }).await
}

#[tauri::command]
pub async fn end_call(app: AppHandle, id: String) -> Res<()> {
    ask(&app, |reply| CallCommand::End { id, reply }).await
}

#[tauri::command]
pub async fn set_call_muted(app: AppHandle, id: String, muted: bool) -> Res<()> {
    ask(&app, |reply| CallCommand::SetMuted { id, muted, reply }).await
}

#[tauri::command]
pub async fn clear_call_log(app: AppHandle) -> Res<()> {
    let handle = app.clone();
    blocking(move || {
        handle
            .state::<AppState>()
            .store
            .clear_calls()
            .map_err(|e| format!("Não deu para limpar o histórico: {e:#}"))
    })
    .await?;
    if let Err(err) = app.emit(WA_EVENT, BackendEvent::CallsChanged) {
        log::warn!("não deu para emitir {WA_EVENT}: {err}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn dtos_match_types_ts() {
        let entry = CallLogEntry {
            id: "C1".into(),
            peer: "5511@s.whatsapp.net".into(),
            peer_name: "Ana".into(),
            avatar_url: None,
            video: false,
            direction: CallDirection::Incoming,
            outcome: CallOutcome::Elsewhere,
            timestamp: 10,
            duration_secs: None,
            count: 3,
        };
        assert_eq!(
            serde_json::to_value(entry).expect("serializa"),
            json!({
                "id": "C1", "peer": "5511@s.whatsapp.net", "peerName": "Ana", "avatarUrl": null,
                "video": false, "direction": "incoming", "outcome": "elsewhere", "timestamp": 10,
                "durationSecs": null, "count": 3
            })
        );
        let call = ActiveCall {
            id: "C2".into(),
            peer: "p".into(),
            peer_name: "P".into(),
            avatar_url: Some("u".into()),
            direction: CallDirection::Outgoing,
            video: false,
            state: ActiveCallState::Connecting,
            started_at: None,
            muted: true,
            end_reason: None,
        };
        assert_eq!(
            serde_json::to_value(BackendEvent::Call { call }).expect("serializa"),
            json!({
                "type": "call",
                "call": {
                    "id": "C2", "peer": "p", "peerName": "P", "avatarUrl": "u",
                    "direction": "outgoing", "video": false, "state": "connecting",
                    "startedAt": null, "muted": true, "endReason": null
                }
            })
        );
        assert_eq!(
            serde_json::to_value(BackendEvent::CallsChanged).expect("serializa"),
            json!({ "type": "callsChanged" })
        );
        for (state, text) in [
            (ActiveCallState::Ringing, "ringing"),
            (ActiveCallState::Calling, "calling"),
            (ActiveCallState::Active, "active"),
            (ActiveCallState::Ended, "ended"),
        ] {
            assert_eq!(serde_json::to_value(state).expect("serializa"), json!(text));
        }
        for (outcome, text) in [
            (CallOutcome::Answered, "answered"),
            (CallOutcome::Missed, "missed"),
            (CallOutcome::Declined, "declined"),
            (CallOutcome::Unanswered, "unanswered"),
        ] {
            assert_eq!(
                serde_json::to_value(outcome).expect("serializa"),
                json!(text)
            );
        }
    }
}
