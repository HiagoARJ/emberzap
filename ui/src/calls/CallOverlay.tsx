/**
 * Sobreposição de ligação, sempre montada pelo App. Escuta o evento `call` do backend:
 *   - recebida (`ringing`): cartão no canto superior direito com Recusar/Atender e toque próprio;
 *   - em andamento (`calling`/`connecting`/`active`): janela compacta arrastável, com cronômetro,
 *     microfone (clique = silenciar; clique longo, botão direito, seta ou ↑/↓ = escolher a entrada),
 *     alto-falante (escolher a saída) e encerrar;
 *   - `ended`: mostra o motivo por 2 s e some.
 *
 * Os botões da janela não têm dica flutuante (o ícone é óbvio; o nome vai no `aria-label`) e os
 * menus abrem abaixo deles — nada cobre o nome nem o cronômetro.
 *
 *   <CallOverlay />
 */
import { AnimatePresence, motion, useDragControls } from "motion/react";
import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import { toast } from "sonner";
import { Avatar } from "@/components/Avatar";
import { Menu, type MenuEntry } from "@/components/Menu";
import { pop } from "@/components/motion";
import { IconCall, IconChevronDown, IconEndCall, IconLock, IconMic, IconMicOff, IconUnmuted } from "@/icons";
import { cn } from "@/lib/cn";
import { errorMessage } from "@/lib/ipc";
import type { ActiveCall, AudioDevices } from "@/lib/types";
import { useSettings } from "@/stores/settings";
import { backend } from "./backend";
import { callStatusText, createTicker, deviceChoices } from "./logic";
import { ENDED_LINGER_MS, HIDDEN, overlayReducer, shouldRing } from "./overlay-state";
import { useCallOverlayUi, type DeviceMenu } from "./overlay-ui";
import { startRingtone } from "./ringtone";
import { Unavailable } from "./ui";

function fail(context: string) {
  return (e: unknown) => toast.error(errorMessage(e), { description: context });
}

function useElapsed(startedAt: number | null): string | null {
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    if (startedAt == null) {
      setText(null);
      return;
    }
    return createTicker(startedAt, setText);
  }, [startedAt]);
  return text;
}

export function CallOverlay() {
  const [state, dispatch] = useReducer(overlayReducer, HIDDEN);
  const bounds = useRef<HTMLDivElement>(null);

  // Eventos do backend + a ligação que já estava em andamento quando a tela montou.
  useEffect(() => {
    let off: (() => void) | null = null;
    let dead = false;
    void backend
      .onBackendEvent((ev) => {
        if (ev.type === "call") dispatch({ type: "call", call: ev.call });
      })
      .then((f) => (dead ? f() : (off = f)))
      .catch(() => undefined);
    void backend.api
      .activeCall()
      .then((c) => !dead && c && dispatch({ type: "call", call: c }))
      .catch(() => undefined);
    return () => {
      dead = true;
      off?.();
    };
  }, []);

  const ringing = shouldRing(state);
  useEffect(() => (ringing ? startRingtone() : undefined), [ringing]);

  const endedId = state.phase === "ended" ? state.call.id : null;
  useEffect(() => {
    if (!endedId) return;
    const t = setTimeout(() => dispatch({ type: "dismiss", id: endedId }), ENDED_LINGER_MS);
    return () => clearTimeout(t);
  }, [endedId]);

  const toggleMute = useCallback((call: ActiveCall) => {
    const muted = !call.muted;
    dispatch({ type: "patch", id: call.id, patch: { muted } });
    backend.api.setCallMuted(call.id, muted).catch((e) => {
      dispatch({ type: "patch", id: call.id, patch: { muted: !muted } });
      fail("Microfone")(e);
    });
  }, []);

  return (
    <div ref={bounds} className="pointer-events-none fixed inset-0 z-[70]" aria-live="polite">
      <AnimatePresence>
        {state.phase === "incoming" && (
          <IncomingCard
            key={`in-${state.call.id}`}
            call={state.call}
            onAccept={() => void backend.api.acceptCall(state.call.id).catch(fail("Atender ligação"))}
            onReject={() => void backend.api.rejectCall(state.call.id).catch(fail("Recusar ligação"))}
          />
        )}
        {(state.phase === "ongoing" || state.phase === "ended") && (
          <CallWindow
            key={`call-${state.call.id}`}
            call={state.call}
            ended={state.phase === "ended"}
            bounds={bounds}
            onMute={() => toggleMute(state.call)}
            onEnd={() => void backend.api.endCall(state.call.id).catch(fail("Encerrar ligação"))}
          />
        )}
      </AnimatePresence>
    </div>
  );
}

function IncomingCard({ call, onAccept, onReject }: { call: ActiveCall; onAccept: () => void; onReject: () => void }) {
  return (
    <motion.div
      role="alertdialog"
      aria-label={`Ligação recebida de ${call.peerName}`}
      initial={{ opacity: 0, y: -14, scale: 0.97 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: -10, scale: 0.98 }}
      transition={pop}
      className="fz-popover pointer-events-auto absolute top-[52px] right-4 w-[352px] rounded-2xl p-4"
    >
      <div className="flex items-center gap-3.5">
        <span className="relative flex">
          <span className="fz-pulse absolute -inset-1 rounded-full ring-2 ring-accent/60" aria-hidden />
          <Avatar jid={call.peer} name={call.peerName} url={call.avatarUrl} size={52} />
        </span>
        <div className="min-w-0 flex-1">
          <p className="truncate text-[16px] font-semibold text-fg">{call.peerName}</p>
          <p className="truncate text-[13px] text-muted">{call.video ? "Ligação de vídeo do WhatsApp" : "Ligação de voz do WhatsApp"}</p>
        </div>
      </div>
      <div className="mt-4 flex gap-2.5">
        <button
          type="button"
          onClick={onReject}
          className="flex h-10 flex-1 cursor-pointer items-center justify-center gap-2 rounded-full bg-danger text-[14px] font-medium text-white transition-[filter] hover:brightness-110 active:scale-[0.98]"
        >
          <IconEndCall size={18} />
          Recusar
        </button>
        {call.video ? (
          <Unavailable side="bottom" className="flex flex-1">
            {(p) => (
              <button type="button" {...p} className="flex h-10 flex-1 cursor-not-allowed items-center justify-center gap-2 rounded-full bg-accent text-[14px] font-medium text-on-accent opacity-50">
                <IconCall size={18} />
                Atender
              </button>
            )}
          </Unavailable>
        ) : (
          <button
            type="button"
            onClick={onAccept}
            data-autofocus
            className="flex h-10 flex-1 cursor-pointer items-center justify-center gap-2 rounded-full bg-accent text-[14px] font-medium text-on-accent transition-[filter] hover:brightness-110 active:scale-[0.98]"
          >
            <IconCall size={18} />
            Atender
          </button>
        )}
      </div>
    </motion.div>
  );
}

const ROUND = "flex cursor-pointer items-center justify-center rounded-full transition-[filter,background-color,color] active:scale-95 disabled:cursor-not-allowed disabled:opacity-40";
const NEUTRAL = "h-12 w-12 bg-surface-hover text-fg hover:brightness-125";
const LONG_PRESS_MS = 500;

/** Dispositivos de áudio, lidos quando um menu abre (podem ter sido plugados/tirados). */
function useAudioDevices(open: boolean): AudioDevices | null {
  const [devices, setDevices] = useState<AudioDevices | null>(null);
  useEffect(() => {
    if (!open) return;
    let dead = false;
    backend.api
      .listAudioDevices()
      .then((d) => !dead && setDevices(d))
      .catch((e) => {
        if (dead) return;
        fail("Dispositivos de áudio")(e);
        useCallOverlayUi.getState().setDeviceMenu(null);
      });
    return () => {
      dead = true;
    };
  }, [open]);
  return devices;
}

function deviceMenuItems(kind: Exclude<DeviceMenu, null>, devices: AudioDevices | null, current: string | null): MenuEntry[] {
  const head: MenuEntry = { section: kind === "output" ? "Saída de áudio" : "Microfone" };
  const list = devices ? (kind === "output" ? devices.outputs : devices.inputs) : null;
  if (!list) return [head, { label: "Procurando dispositivos…", disabled: true, onSelect: () => undefined }];
  return [
    head,
    ...deviceChoices(list, current).map<MenuEntry>((c) => ({
      label: c.label,
      note: c.note,
      checked: c.checked,
      onSelect: () => void useSettings.getState().update(kind === "output" ? { outputDevice: c.id } : { inputDevice: c.id }),
    })),
  ];
}

function CallWindow({ call, ended, bounds, onMute, onEnd }: { call: ActiveCall; ended: boolean; bounds: React.RefObject<HTMLDivElement | null>; onMute: () => void; onEnd: () => void }) {
  const drag = useDragControls();
  const elapsed = useElapsed(call.state === "active" ? call.startedAt : null);
  const status = callStatusText(call, elapsed);
  const live = call.state === "active";
  const menu = useCallOverlayUi((s) => s.deviceMenu);
  const setMenu = useCallOverlayUi((s) => s.setDeviceMenu);
  const inputDevice = useSettings((s) => s.settings.inputDevice);
  const outputDevice = useSettings((s) => s.settings.outputDevice);
  const devices = useAudioDevices(menu !== null);
  const micRef = useRef<HTMLButtonElement>(null);
  const speakerRef = useRef<HTMLButtonElement>(null);
  const press = useRef<{ timer: ReturnType<typeof setTimeout> | undefined; fired: boolean }>({ timer: undefined, fired: false });
  // O menu fecha no `pointerdown` fora dele; o `click` que vem logo depois no mesmo botão não pode reabrir.
  const closed = useRef<{ kind: DeviceMenu; at: number }>({ kind: null, at: 0 });

  useEffect(() => () => useCallOverlayUi.getState().setDeviceMenu(null), []);
  useEffect(() => {
    if (ended) setMenu(null);
  }, [ended, setMenu]);

  const toggle = (kind: Exclude<DeviceMenu, null>) => {
    if (closed.current.kind === kind && Date.now() - closed.current.at < 300) return;
    setMenu(menu === kind ? null : kind);
  };
  const cancelPress = () => clearTimeout(press.current.timer);

  return (
    <motion.div
      role="dialog"
      aria-label={`Ligação com ${call.peerName}`}
      drag
      dragControls={drag}
      dragListener={false}
      dragMomentum={false}
      dragElastic={0}
      dragConstraints={bounds}
      onPointerDown={(e) => {
        // O menu está em portal: o evento dele chega aqui pela árvore do React, mas não arrasta.
        if (!e.currentTarget.contains(e.target as Node) || (e.target as HTMLElement).closest("button")) return;
        drag.start(e);
      }}
      initial={{ opacity: 0, scale: 0.94, y: 10 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.96 }}
      transition={pop}
      className="fz-dialog pointer-events-auto absolute top-[64px] right-6 flex w-[300px] cursor-grab touch-none flex-col items-center rounded-[20px] px-5 pt-3 pb-5 select-none active:cursor-grabbing"
    >
      <div className="flex w-full items-center justify-between text-[12px] text-muted">
        <span className="flex items-center gap-1.5">
          <IconLock size={12} />
          Ligação de voz
        </span>
        <span className="rounded-full bg-warn-soft px-2 py-0.5 text-[11px] font-medium text-warn">Experimental</span>
      </div>
      <div className="mt-5">
        <Avatar jid={call.peer} name={call.peerName} url={call.avatarUrl} size={96} className={cn(!live && !ended && "fz-pulse")} />
      </div>
      <p className="mt-3.5 max-w-full truncate text-[19px] font-semibold text-fg">{call.peerName}</p>
      <p className={cn("mt-0.5 h-5 text-[14px] tabular-nums", ended ? "text-danger" : live ? "text-accent" : "text-muted")} aria-live="polite">
        {status}
      </p>
      <div className="mt-6 flex items-center gap-4">
        {/* Microfone: clique silencia; clique longo, botão direito, setas ou a seta escolhem a entrada. */}
        <span className="relative flex">
          <button
            ref={micRef}
            type="button"
            aria-label={call.muted ? "Ativar microfone" : "Silenciar microfone"}
            aria-pressed={call.muted}
            aria-haspopup="menu"
            aria-keyshortcuts="ArrowUp ArrowDown"
            disabled={ended}
            onPointerDown={(e) => {
              if (e.button !== 0) return;
              press.current.fired = false;
              cancelPress();
              press.current.timer = setTimeout(() => {
                press.current.fired = true;
                setMenu("input");
              }, LONG_PRESS_MS);
            }}
            onPointerUp={cancelPress}
            onPointerLeave={cancelPress}
            onPointerCancel={cancelPress}
            onClick={() => {
              if (press.current.fired) {
                press.current.fired = false;
                return;
              }
              onMute();
            }}
            onContextMenu={(e) => {
              e.preventDefault();
              setMenu("input");
            }}
            onKeyDown={(e) => {
              if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                e.preventDefault();
                setMenu("input");
              }
            }}
            className={cn(ROUND, call.muted ? "h-12 w-12 bg-fg text-panel" : NEUTRAL)}
          >
            {call.muted ? <IconMicOff size={21} /> : <IconMic size={21} />}
          </button>
          <button
            type="button"
            aria-label="Escolher microfone"
            aria-haspopup="menu"
            aria-expanded={menu === "input"}
            disabled={ended}
            onClick={() => toggle("input")}
            className="absolute -right-1 -bottom-1 flex h-[22px] w-[22px] cursor-pointer items-center justify-center rounded-full border-2 border-panel bg-surface-hover text-fg transition-[filter] hover:brightness-125 disabled:cursor-not-allowed disabled:opacity-40"
          >
            <IconChevronDown size={12} strokeWidth={2.4} />
          </button>
        </span>
        <button
          ref={speakerRef}
          type="button"
          aria-label="Alto-falante: escolher a saída de áudio"
          aria-haspopup="menu"
          aria-expanded={menu === "output"}
          disabled={ended}
          onClick={() => toggle("output")}
          className={cn(ROUND, menu === "output" ? "h-12 w-12 bg-fg text-panel" : NEUTRAL)}
        >
          <IconUnmuted size={21} />
        </button>
        <button type="button" aria-label="Encerrar ligação" disabled={ended} onClick={onEnd} className={cn(ROUND, "h-[54px] w-[54px] bg-danger text-white hover:brightness-110")}>
          <IconEndCall size={24} />
        </button>
      </div>
      <Menu
        open={menu !== null}
        onClose={() => {
          closed.current = { kind: menu, at: Date.now() };
          setMenu(null);
        }}
        anchor={menu === "output" ? speakerRef.current : micRef.current}
        align={menu === "output" ? "end" : "start"}
        width={320}
        label={menu === "output" ? "Saída de áudio" : "Microfone"}
        items={menu ? deviceMenuItems(menu, devices, menu === "output" ? outputDevice : inputDevice) : []}
      />
    </motion.div>
  );
}
