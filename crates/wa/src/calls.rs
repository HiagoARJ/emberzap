//! Ligações: os eventos `<call>` da `whatsapp-rust` viram o histórico no store e o
//! `Event::Call` da ligação em andamento; os `CallCommand` usam a API `voip` da biblioteca
//! (voz 1:1 com o codec MLOW), com microfone e saída pelo `emberzap-media`.
//!
//! Uma ligação por vez. O estado vive em [`Calls`] (dentro do `Ctx` da sessão) e as
//! transições seguem [`ActiveCall`]: quem encerra chama [`finish`], que grava o histórico,
//! solta o áudio e avisa a interface uma vez só, venha o fim da sinalização, da mídia, de um
//! prazo ou de um comando.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow, bail};
use emberzap_core::{
    ActiveCall, CallCommand, CallDevices, CallDirection, CallOutcome, CallRecord, CallState,
    ChatKind, EndCause, Event,
};
use emberzap_media::CallAudio;
use whatsapp_rust::types::call::{
    CallAction, CallEndedElsewhere, ElsewhereOutcome, IncomingCall, MissedCall,
};
use whatsapp_rust::types::events::Event as WaEvent;
use whatsapp_rust::voip::{CallEvent, CallHandle};
use whatsapp_rust::{CallError, Jid, async_channel};

use crate::ctx::Ctx;
use crate::jids::{LidMap, OwnIds, parse_bare};

/// Sem `<terminate>` do servidor, uma ligação recebida para de tocar sozinha depois disso.
const RING_TIMEOUT: Duration = Duration::from_secs(90);
/// Ligação feita que ninguém atendeu.
const DIAL_TIMEOUT: Duration = Duration::from_secs(60);
/// Atendida, mas a mídia não conectou.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// A mídia acaba um pouco antes de o `<terminate>`/`<reject>` ser processado; esperar este
/// tanto deixa a sinalização dar o motivo certo ("Recusada" em vez de "Ligação encerrada").
const ENDED_GRACE: Duration = Duration::from_millis(700);
/// Call-ids já encerrados lembrados, para um evento atrasado não reabrir nem duplicar.
const RECENT_IDS: usize = 64;
// Fila curta: quadros velhos do microfone só viram atraso na conversa.
const MIC_QUEUE: usize = 2;
const PLAYOUT_QUEUE: usize = 8;

const GROUP_UNSUPPORTED: &str =
    "Ligações em grupo ainda não funcionam no EmberZap; atenda pelo celular.";
const VIDEO_UNSUPPORTED: &str =
    "Chamadas de vídeo ainda não funcionam no EmberZap; atenda pelo celular.";

#[derive(Default)]
pub(crate) struct Calls {
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    live: Option<Live>,
    /// Ligação sendo iniciada ou atendida (entre o comando e a resposta da biblioteca).
    busy: bool,
    recent: VecDeque<String>,
}

struct Live {
    call: ActiveCall,
    group: bool,
    /// A oferta recebida, para atender ou recusar.
    offer: Option<IncomingCall>,
    handle: Option<CallHandle>,
    audio: Option<CallAudio>,
    /// Ligação feita: a outra pessoa atendeu.
    peer_accepted: bool,
    /// O servidor de mídia aceitou a alocação.
    media_up: bool,
}

impl Inner {
    fn seen(&self, id: &str) -> bool {
        self.recent.iter().any(|known| known == id)
    }

    fn remember(&mut self, id: &str) {
        if self.recent.len() >= RECENT_IDS {
            self.recent.pop_front();
        }
        self.recent.push_back(id.to_owned());
    }

    fn live_mut(&mut self, id: &str) -> Option<&mut Live> {
        self.live.as_mut().filter(|live| live.call.id == id)
    }

    fn in_call(&self) -> bool {
        self.busy || self.live.as_ref().is_some_and(|live| !live.call.is_ended())
    }
}

impl Calls {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

// ───────────────────────────── Eventos da biblioteca ─────────────────────────────

pub(crate) async fn on_event(ctx: &Ctx, event: &WaEvent) {
    match event {
        WaEvent::IncomingCall(call) => on_signal(ctx, call).await,
        WaEvent::MissedCall(missed) => on_missed(ctx, missed).await,
        WaEvent::CallEndedElsewhere(elsewhere) => on_elsewhere(ctx, elsewhere).await,
        _ => {}
    }
}

async fn on_signal(ctx: &Ctx, signal: &IncomingCall) {
    match &signal.action {
        CallAction::Offer {
            call_id,
            call_creator,
            caller_pn,
            is_video,
            group_jid,
            ..
        } => {
            let group = group_jid.is_some() || signal.group.is_some();
            on_offer(
                ctx,
                signal,
                call_id,
                call_creator,
                caller_pn.as_ref(),
                *is_video,
                group,
            )
            .await;
        }
        CallAction::Terminate {
            call_id, reason, ..
        } => finish(ctx, call_id, terminate_cause(reason.as_deref())).await,
        CallAction::Reject {
            call_id, reason, ..
        } => {
            // `busy` vale só para aquele aparelho da pessoa: os outros continuam tocando.
            let outgoing = ctx
                .calls
                .lock()
                .live_mut(call_id)
                .is_some_and(|live| live.call.direction == CallDirection::Outgoing);
            if outgoing && reason.as_deref() != Some("busy") {
                finish(ctx, call_id, EndCause::Declined).await;
            }
        }
        CallAction::Accept { call_id, .. } => on_peer_accept(ctx, call_id),
        _ => {}
    }
}

/// `reason` do `<terminate>`, como o WhatsApp Web interpreta.
fn terminate_cause(reason: Option<&str>) -> EndCause {
    match reason {
        Some("accepted_elsewhere") => EndCause::AcceptedElsewhere,
        Some("rejected_elsewhere") => EndCause::RejectedElsewhere,
        Some("timeout") => EndCause::Timeout,
        Some("busy") => EndCause::Busy,
        _ => EndCause::Remote,
    }
}

async fn on_offer(
    ctx: &Ctx,
    signal: &IncomingCall,
    call_id: &str,
    creator: &Jid,
    caller_pn: Option<&Jid>,
    video: bool,
    group: bool,
) {
    if OwnIds::from_client(&ctx.client).is_me(&creator.to_non_ad_string()) {
        // Ligação feita por outro aparelho da própria conta.
        return;
    }
    let peer = peer_of(ctx, creator, caller_pn).await;
    let call = {
        let mut inner = ctx.calls.lock();
        if inner.seen(call_id) || inner.live_mut(call_id).is_some() {
            return;
        }
        if inner.in_call() {
            // Já numa ligação: esta continua tocando nos outros aparelhos e, se ninguém
            // atender, chega como perdida.
            log::info!("ligação recebida durante outra; não toca aqui");
            return;
        }
        let call = ActiveCall::incoming(call_id, peer, video, now());
        inner.live = Some(Live {
            call: call.clone(),
            group,
            offer: Some(signal.clone()),
            handle: None,
            audio: None,
            peer_accepted: false,
            media_up: false,
        });
        call
    };
    log::info!("ligação recebida ({})", if video { "vídeo" } else { "voz" });
    ctx.emit(Event::Call(call));
    let ctx = ctx.clone();
    let id = call_id.to_owned();
    tokio::spawn(async move {
        tokio::time::sleep(RING_TIMEOUT).await;
        if state_of(&ctx, &id) == Some(CallState::Ringing) {
            finish(&ctx, &id, EndCause::Timeout).await;
        }
    });
}

async fn on_missed(ctx: &Ctx, missed: &MissedCall) {
    if ctx.calls.lock().live_mut(&missed.call_id).is_some() {
        finish(ctx, &missed.call_id, EndCause::Remote).await;
        return;
    }
    if ctx.calls.lock().seen(&missed.call_id) {
        return;
    }
    // Oferta antiga reenviada ao reconectar, ou uma que tocou enquanto havia outra ligação.
    let peer = peer_of(ctx, &missed.from, None).await;
    let record = CallRecord {
        id: missed.call_id.clone(),
        peer,
        video: false,
        direction: CallDirection::Incoming,
        outcome: CallOutcome::Missed,
        timestamp: missed.timestamp.timestamp(),
        duration_secs: None,
    };
    ctx.calls.lock().remember(&missed.call_id);
    save(ctx, record).await;
}

async fn on_elsewhere(ctx: &Ctx, elsewhere: &CallEndedElsewhere) {
    let cause = match elsewhere.outcome {
        ElsewhereOutcome::Accepted => EndCause::AcceptedElsewhere,
        _ => EndCause::RejectedElsewhere,
    };
    finish(ctx, &elsewhere.call_id, cause).await;
}

fn on_peer_accept(ctx: &Ctx, call_id: &str) {
    let changed = {
        let mut inner = ctx.calls.lock();
        let Some(live) = inner.live_mut(call_id) else {
            return;
        };
        if live.call.direction != CallDirection::Outgoing || live.peer_accepted {
            return;
        }
        live.peer_accepted = true;
        let mut changed = live.call.connecting();
        if live.media_up {
            changed |= live.call.activate(now());
        }
        changed.then(|| live.call.clone())
    };
    if let Some(call) = changed {
        ctx.emit(Event::Call(call));
    }
    arm_connect_timeout(ctx, call_id);
}

/// JID de telefone do outro lado, quando conhecido (o `<call>` chega em LID).
async fn peer_of(ctx: &Ctx, jid: &Jid, pn: Option<&Jid>) -> String {
    let mut lids = LidMap::default();
    OwnIds::from_client(&ctx.client).teach(&mut lids);
    if let Some(pn) = pn {
        lids.learn_pair(jid, pn);
    }
    lids.resolve(&ctx.client, &[jid]).await;
    lids.normalize(jid)
}

// ───────────────────────────── Fim da ligação ─────────────────────────────

fn state_of(ctx: &Ctx, id: &str) -> Option<CallState> {
    ctx.calls.lock().live_mut(id).map(|live| live.call.state)
}

/// Encerra a ligação `id` (se ainda é a atual): grava o histórico, solta mídia e áudio e
/// emite o estado final. Não fala com a outra pessoa: quem encerra por aqui já mandou o
/// `<terminate>`/`<reject>` ou está reagindo a um.
async fn finish(ctx: &Ctx, id: &str, cause: EndCause) {
    let ended = {
        let mut inner = ctx.calls.lock();
        let Some(live) = inner.live_mut(id) else {
            return;
        };
        let Some(record) = live.call.end(cause, now()) else {
            return;
        };
        let call = live.call.clone();
        let handle = live.handle.take();
        let audio = live.audio.take();
        inner.live = None;
        inner.remember(id);
        (record, call, handle, audio)
    };
    let (record, call, handle, audio) = ended;
    drop(audio);
    if let Some(handle) = handle {
        handle.hangup().await;
    }
    log::info!("ligação encerrada ({:?})", record.outcome);
    ctx.emit(Event::Call(call));
    save(ctx, record).await;
}

async fn save(ctx: &Ctx, record: CallRecord) {
    let store = ctx.store.clone();
    match tokio::task::spawn_blocking(move || store.upsert_call(&record)).await {
        Ok(Ok(())) => ctx.emit(Event::CallsChanged),
        Ok(Err(e)) => ctx.error("Histórico de ligações", format!("{e:#}")),
        Err(e) => ctx.error("Histórico de ligações", e),
    }
}

/// A sessão caiu: a ligação não tem como continuar.
pub(crate) async fn on_session_end(ctx: &Ctx) {
    let id = ctx
        .calls
        .lock()
        .live
        .as_ref()
        .map(|live| live.call.id.clone());
    if let Some(id) = id {
        finish(
            ctx,
            &id,
            EndCause::Failed("sem conexão com o WhatsApp".into()),
        )
        .await;
    }
}

// ───────────────────────────── Comandos ─────────────────────────────

pub(crate) async fn handle(ctx: &Ctx, command: CallCommand) {
    let reply = command.reply().clone();
    let result = match command {
        CallCommand::Start { peer, devices, .. } => start(ctx, &peer, devices).await,
        CallCommand::Accept { id, devices, .. } => accept(ctx, &id, devices).await,
        CallCommand::Reject { id, .. } => reject(ctx, &id).await,
        CallCommand::End { id, .. } => end(ctx, &id).await,
        CallCommand::SetMuted { id, muted, .. } => set_muted(ctx, &id, muted),
        CallCommand::SetDevices { devices, .. } => {
            set_devices(ctx, &devices);
            Ok(())
        }
    };
    if let Err(err) = &result {
        log::warn!("ligação: {err:#}");
    }
    reply.send(result.map_err(|err| format!("{err:#}")));
}

/// Libera `Inner::busy` mesmo se a tarefa for cancelada no meio.
struct BusyGuard<'a>(&'a Calls);

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        self.0.lock().busy = false;
    }
}

fn call_error(action: &str, error: &CallError) -> anyhow::Error {
    match error {
        CallError::NoDevices => anyhow!("Esse número não tem WhatsApp."),
        other => anyhow!("{action}: o WhatsApp recusou ({other})"),
    }
}

/// Abre microfone e saída e liga cada ponta a um canal da biblioteca.
async fn open_audio(
    devices: CallDevices,
) -> Result<(
    CallAudio,
    async_channel::Receiver<Vec<i16>>,
    async_channel::Sender<Vec<i16>>,
)> {
    let (mic_tx, mic_rx) = async_channel::bounded::<Vec<i16>>(MIC_QUEUE);
    let (play_tx, play_rx) = async_channel::bounded::<Vec<i16>>(PLAYOUT_QUEUE);
    let audio = tokio::task::spawn_blocking(move || {
        CallAudio::start(
            devices.input.as_deref(),
            devices.output.as_deref(),
            move |frame| {
                // Cheio = a ligação ainda não começou a ler; quadro perdido não faz falta.
                let _ = mic_tx.try_send(frame);
            },
        )
    })
    .await
    .map_err(|e| anyhow!("abertura do áudio interrompida: {e}"))?
    .map_err(|e| anyhow!("Não deu para abrir o microfone ou a saída de áudio: {e:#}"))?;
    let playout = audio.playout();
    tokio::spawn(async move {
        // Termina quando a biblioteca solta o lado de envio (fim da ligação).
        while let Ok(frame) = play_rx.recv().await {
            if !playout.push(frame) {
                break;
            }
        }
    });
    Ok((audio, mic_rx, play_tx))
}

async fn start(ctx: &Ctx, peer: &str, devices: CallDevices) -> Result<()> {
    if ChatKind::from_jid(peer) != ChatKind::Direct {
        bail!("Ligações em grupo ainda não funcionam no EmberZap; ligue pelo celular.");
    }
    let target = parse_bare(peer).ok_or_else(|| anyhow!("Contato inválido."))?;
    if !ctx.client.is_connected() {
        bail!("Sem conexão com o WhatsApp.");
    }
    {
        let mut inner = ctx.calls.lock();
        if inner.in_call() {
            bail!("Já existe uma ligação em andamento.");
        }
        inner.busy = true;
    }
    let _busy = BusyGuard(&ctx.calls);
    let (audio, mic, playout) = open_audio(devices).await?;
    let handle = ctx
        .client
        .voip()
        .call(&target)
        .audio(mic, playout)
        .start()
        .await
        .map_err(|e| call_error("Ligar", &e))?;
    let id = handle.call_id().to_owned();
    let call = ActiveCall::outgoing(id.clone(), peer, now());
    {
        let mut inner = ctx.calls.lock();
        inner.live = Some(Live {
            call: call.clone(),
            group: false,
            offer: None,
            handle: Some(handle.clone()),
            audio: Some(audio),
            peer_accepted: false,
            media_up: false,
        });
    }
    log::info!("ligação feita");
    ctx.emit(Event::Call(call));
    spawn_watch(ctx, handle);
    let ctx = ctx.clone();
    tokio::spawn(async move {
        tokio::time::sleep(DIAL_TIMEOUT).await;
        if state_of(&ctx, &id) == Some(CallState::Calling) {
            hang_up(&ctx, &id, EndCause::Timeout).await;
        }
    });
    Ok(())
}

async fn accept(ctx: &Ctx, id: &str, devices: CallDevices) -> Result<()> {
    let (offer, call) = {
        let mut inner = ctx.calls.lock();
        if inner.busy {
            bail!("A ligação já está sendo atendida.");
        }
        let live = inner
            .live_mut(id)
            .filter(|live| live.call.state == CallState::Ringing)
            .ok_or_else(|| anyhow!("Essa ligação já terminou."))?;
        if live.group {
            bail!(GROUP_UNSUPPORTED);
        }
        if live.call.video {
            bail!(VIDEO_UNSUPPORTED);
        }
        let offer = live
            .offer
            .clone()
            .ok_or_else(|| anyhow!("Essa ligação já terminou."))?;
        live.call.connecting();
        let call = live.call.clone();
        inner.busy = true;
        (offer, call)
    };
    let _busy = BusyGuard(&ctx.calls);
    ctx.emit(Event::Call(call));
    let answered = async {
        let (audio, mic, playout) = open_audio(devices).await?;
        let handle = ctx
            .client
            .voip()
            .accept(&offer)
            .audio(mic, playout)
            .start()
            .await
            .map_err(|e| call_error("Atender", &e))?;
        Ok::<_, anyhow::Error>((audio, handle))
    }
    .await;
    let (audio, handle) = match answered {
        Ok(parts) => parts,
        Err(e) => {
            // Avisa o outro lado para não ficar tocando lá com a ligação morta aqui.
            if let Err(reject) = ctx.client.voip().reject(&offer).await {
                log::debug!("recusa depois de falhar ao atender: {reject}");
            }
            finish(ctx, id, EndCause::Failed(short(&e))).await;
            return Err(e);
        }
    };
    let attached = {
        let mut inner = ctx.calls.lock();
        match inner.live_mut(id) {
            Some(live) => {
                // O microfone pode ter sido silenciado enquanto tocava.
                handle.set_muted(live.call.muted);
                live.handle = Some(handle.clone());
                live.audio = Some(audio);
                live.offer = None;
                true
            }
            None => false,
        }
    };
    if !attached {
        // Encerrada (por aqui ou pelo outro lado) enquanto atendia: o `<accept>` já foi.
        let peer = handle.peer_jid();
        if let Err(e) = ctx
            .client
            .voip()
            .terminate(id, &peer, handle.call_creator())
            .await
        {
            log::debug!("aviso de fim depois de atender não enviado: {e}");
        }
        handle.hangup().await;
        bail!("A ligação terminou antes de conectar.");
    }
    log::info!("ligação atendida");
    spawn_watch(ctx, handle);
    arm_connect_timeout(ctx, id);
    Ok(())
}

fn short(error: &anyhow::Error) -> String {
    let text = format!("{error:#}");
    text.chars().take(120).collect()
}

async fn reject(ctx: &Ctx, id: &str) -> Result<()> {
    let ringing = {
        let mut inner = ctx.calls.lock();
        inner
            .live_mut(id)
            .map(|live| (live.call.state == CallState::Ringing, live.offer.clone()))
    };
    let offer = match ringing {
        None => return Ok(()),
        Some((false, _)) => {
            hang_up(ctx, id, EndCause::Local).await;
            return Ok(());
        }
        Some((true, offer)) => offer,
    };
    let sent = match offer {
        Some(offer) => ctx
            .client
            .voip()
            .reject(&offer)
            .await
            .map_err(|e| call_error("Recusar", &e)),
        None => Ok(()),
    };
    // Mesmo sem o aviso chegar, aqui ela para de tocar (o celular continua podendo atender).
    finish(ctx, id, EndCause::Local).await;
    sent
}

async fn end(ctx: &Ctx, id: &str) -> Result<()> {
    let ringing = state_of(ctx, id) == Some(CallState::Ringing);
    if ringing {
        return reject(ctx, id).await;
    }
    hang_up(ctx, id, EndCause::Local).await;
    Ok(())
}

/// Manda o `<terminate>` (se a ligação já tem sinalização) e encerra aqui.
async fn hang_up(ctx: &Ctx, id: &str, cause: EndCause) {
    let handle = ctx
        .calls
        .lock()
        .live_mut(id)
        .and_then(|live| live.handle.clone());
    if let Some(handle) = handle {
        let peer = handle.peer_jid();
        if let Err(e) = ctx
            .client
            .voip()
            .terminate(id, &peer, handle.call_creator())
            .await
        {
            log::warn!("aviso de fim da ligação não enviado: {e}");
        }
    }
    finish(ctx, id, cause).await;
}

/// Troca microfone/saída da ligação em andamento (a que ainda toca abre já com os novos).
fn set_devices(ctx: &Ctx, devices: &CallDevices) {
    if let Some(audio) = ctx
        .calls
        .lock()
        .live
        .as_ref()
        .and_then(|live| live.audio.as_ref())
    {
        audio.set_devices(devices.input.as_deref(), devices.output.as_deref());
    }
}

fn set_muted(ctx: &Ctx, id: &str, muted: bool) -> Result<()> {
    let call = {
        let mut inner = ctx.calls.lock();
        let live = inner
            .live_mut(id)
            .ok_or_else(|| anyhow!("Essa ligação já terminou."))?;
        if let Some(handle) = &live.handle {
            handle.set_muted(muted);
        }
        if live.call.muted == muted {
            return Ok(());
        }
        live.call.muted = muted;
        live.call.clone()
    };
    ctx.emit(Event::Call(call));
    Ok(())
}

// ───────────────────────────── Mídia ─────────────────────────────

fn arm_connect_timeout(ctx: &Ctx, id: &str) {
    let ctx = ctx.clone();
    let id = id.to_owned();
    tokio::spawn(async move {
        tokio::time::sleep(CONNECT_TIMEOUT).await;
        if state_of(&ctx, &id) == Some(CallState::Connecting) {
            hang_up(&ctx, &id, EndCause::Failed("o áudio não conectou".into())).await;
        }
    });
}

/// Acompanha os eventos de mídia da ligação até ela acabar.
fn spawn_watch(ctx: &Ctx, handle: CallHandle) {
    let ctx = ctx.clone();
    tokio::spawn(async move {
        let id = handle.call_id().to_owned();
        let events = handle.events();
        let ended = handle.wait_ended();
        tokio::pin!(ended);
        loop {
            tokio::select! {
                () = &mut ended => break,
                event = events.recv() => match event {
                    Ok(CallEvent::RelayAllocated) => media_up(&ctx, &id),
                    Ok(CallEvent::RelayAllocateFailed(code)) => {
                        let reason = format!("o servidor de mídia recusou ({code})");
                        hang_up(&ctx, &id, EndCause::Failed(reason)).await;
                        return;
                    }
                    Ok(CallEvent::RelayAllocateTimedOut | CallEvent::RelayReconnectTimedOut) => {
                        let reason = "o servidor de mídia não respondeu".to_owned();
                        hang_up(&ctx, &id, EndCause::Failed(reason)).await;
                        return;
                    }
                    Ok(CallEvent::AudioFormatMismatch { .. }) => {
                        let reason = "formato de áudio incompatível".to_owned();
                        finish(&ctx, &id, EndCause::Failed(reason)).await;
                        return;
                    }
                    Ok(_) => {}
                    Err(_) => {
                        // Sem mais eventos: só falta esperar o fim.
                        (&mut ended).await;
                        break;
                    }
                },
            }
        }
        if state_of(&ctx, &id).is_none() {
            return;
        }
        tokio::time::sleep(ENDED_GRACE).await;
        finish(&ctx, &id, EndCause::Remote).await;
    });
}

fn media_up(ctx: &Ctx, id: &str) {
    let changed = {
        let mut inner = ctx.calls.lock();
        let Some(live) = inner.live_mut(id) else {
            return;
        };
        live.media_up = true;
        let ready = match live.call.direction {
            CallDirection::Incoming => live.call.state == CallState::Connecting,
            CallDirection::Outgoing => live.peer_accepted,
        };
        (ready && live.call.activate(now())).then(|| live.call.clone())
    };
    if let Some(call) = changed {
        log::info!("ligação conectada");
        ctx.emit(Event::Call(call));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminate_reasons_map_to_outcomes() {
        assert_eq!(
            terminate_cause(Some("accepted_elsewhere")),
            EndCause::AcceptedElsewhere
        );
        assert_eq!(
            terminate_cause(Some("rejected_elsewhere")),
            EndCause::RejectedElsewhere
        );
        assert_eq!(terminate_cause(Some("timeout")), EndCause::Timeout);
        assert_eq!(terminate_cause(None), EndCause::Remote);
        assert_eq!(terminate_cause(Some("outra")), EndCause::Remote);
        // A pessoa desligou uma ligação recebida que ainda tocava: perdida.
        let mut call = ActiveCall::incoming("C", "p", false, 1);
        call.end(terminate_cause(None), 2);
        assert_eq!(call.end_reason.as_deref(), Some("Ligação perdida"));
    }

    #[test]
    fn recent_ids_are_bounded() {
        let mut inner = Inner::default();
        for n in 0..(RECENT_IDS + 5) {
            inner.remember(&format!("C{n}"));
        }
        assert_eq!(inner.recent.len(), RECENT_IDS);
        assert!(!inner.seen("C0"));
        assert!(inner.seen(&format!("C{}", RECENT_IDS + 4)));
        assert!(!inner.in_call());
        inner.busy = true;
        assert!(inner.in_call());
    }
}
