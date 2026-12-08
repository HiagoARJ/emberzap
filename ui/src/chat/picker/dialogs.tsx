// Diálogos da aba Figurinhas: "Pacotes de figurinhas" (⊕) e "Criar figurinha" (escolher imagem ou
// vídeo → converter → prévia → enviar; o vídeo vira figurinha animada e já traz o som dele). No app, o arquivo vem do diálogo nativo; no navegador, de um
// <input type=file> gravado com `saveTemp`.
import { useRef, useState } from "react";
import { toast } from "sonner";
import { Button, Modal, Spinner } from "@/components";
import { IconAudio, IconDelete, IconMic, IconPlay, IconSend, IconSticker, IconStopRecording, IconUnmuted } from "@/icons";
import type { Jid, StickerPack } from "@/lib/types";
import { pickerBackend } from "./backend";

export function PacksDialog({
  open,
  packs,
  onClose,
  onPick,
}: {
  open: boolean;
  packs: readonly StickerPack[];
  onClose(): void;
  onPick(id: string): void;
}) {
  return (
    <Modal open={open} onClose={onClose} title="Pacotes de figurinhas" icon={IconSticker} width={420}>
      {packs.length ? (
        <ul className="fz-xp-packs">
          {packs.map((p) => (
            <li key={p.id}>
              <button type="button" className="fz-xp-pack" onClick={() => onPick(p.id)}>
                {p.tray ? <img src={p.tray} alt="" draggable={false} loading="lazy" decoding="async" /> : <IconSticker size={28} />}
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-[15px] text-fg">{p.name}</span>
                  <span className="block text-[13px] text-muted">
                    {p.itemCount} {p.itemCount === 1 ? "figurinha" : "figurinhas"}
                  </span>
                </span>
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="text-sm text-muted">Nenhum pacote salvo. Os pacotes que você adicionar no celular aparecem aqui.</p>
      )}
      <p className="mt-3 text-[13px] text-muted">Para adicionar ou remover pacotes, use o WhatsApp no celular.</p>
    </Modal>
  );
}

/** Som da figurinha nova: já convertido (Ogg/Opus, até 10 s). */
export interface StickerSound {
  path: string;
  durationSecs: number;
}

export interface CreateState {
  stage: "idle" | "choosing" | "converting" | "preview" | "sending";
  path: string | null;
  preview: string | null;
  /** Feita de um vídeo (figurinha animada). */
  video: boolean;
  sound: StickerSound | null;
  soundStage: "idle" | "preparing" | "recording";
  recordSecs: number;
  start(): void;
  cancel(): void;
  send(): void;
  chooseSound(): void;
  startRecording(): void;
  stopRecording(): void;
  playSound(): void;
  removeSound(): void;
}

/** Limite do WhatsApp para o som da figurinha. */
const SOUND_MAX_SECS = 10;

function readBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(String(r.result).replace(/^data:[^,]*,/, ""));
    r.onerror = () => reject(r.error ?? new Error("Não foi possível ler o arquivo"));
    r.readAsDataURL(file);
  });
}

const IMAGE_EXT = ["png", "jpg", "jpeg", "webp", "gif"];
const VIDEO_EXT = ["mp4", "mov", "m4v", "webm", "mkv", "avi", "3gp", "wmv"];
const isVideoPath = (path: string) => VIDEO_EXT.includes(path.split(".").pop()?.toLowerCase() ?? "");

/** Navegador: abre o seletor de arquivo e devolve o arquivo escolhido (ou `null` se cancelar). */
function browserPick(accept = "image/png,image/jpeg,image/webp,image/gif,video/*"): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.onchange = () => resolve(input.files?.[0] ?? null);
    input.addEventListener("cancel", () => resolve(null));
    input.click();
  });
}

/** Imagem (figurinha parada) ou vídeo (figurinha animada, com o som dele). */
async function chooseSource(): Promise<{ path: string; preview: string | null; video: boolean } | null> {
  if (pickerBackend.pickImage) {
    const picked = await pickerBackend.pickImage();
    return picked ? { ...picked, video: picked.video ?? isVideoPath(picked.path) } : null;
  }
  if (pickerBackend.native) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({
      multiple: false,
      directory: false,
      title: "Escolha uma imagem ou um vídeo para a figurinha",
      filters: [
        { name: "Imagens e vídeos", extensions: [...IMAGE_EXT, ...VIDEO_EXT] },
        { name: "Imagens", extensions: IMAGE_EXT },
        { name: "Vídeos", extensions: VIDEO_EXT },
      ],
    });
    return typeof path === "string" ? { path, preview: null, video: isVideoPath(path) } : null;
  }
  const file = await browserPick();
  if (!file) return null;
  const path = await pickerBackend.api.saveTemp(file.name, await readBase64(file));
  const video = file.type.startsWith("video/") || isVideoPath(file.name);
  return { path, preview: video ? null : URL.createObjectURL(file), video };
}

/** Arquivo de som: áudio, ou vídeo (o som original dele). */
async function chooseSoundFile(): Promise<string | null> {
  if (pickerBackend.native) {
    const { open } = await import("@tauri-apps/plugin-dialog");
    const path = await open({
      multiple: false,
      directory: false,
      title: "Escolha um áudio (ou um vídeo, para usar o som dele)",
      filters: [{ name: "Áudio ou vídeo", extensions: ["mp3", "m4a", "aac", "ogg", "opus", "wav", "flac", "mp4", "mov", "mkv", "webm"] }],
    });
    return typeof path === "string" ? path : null;
  }
  const file = await browserPick("audio/*,video/*");
  if (!file) return null;
  return pickerBackend.api.saveTemp(file.name, await readBase64(file));
}

async function fileUrl(path: string): Promise<string | null> {
  if (!pickerBackend.native) return null;
  const { convertFileSrc } = await import("@tauri-apps/api/core");
  return convertFileSrc(path);
}

const msg = (e: unknown) => (e instanceof Error ? e.message : String(e));

export function useCreateSticker(chat: Jid, onDone: () => void): CreateState {
  const [stage, setStage] = useState<CreateState["stage"]>("idle");
  const [path, setPath] = useState<string | null>(null);
  const [preview, setPreview] = useState<string | null>(null);
  const [video, setVideo] = useState(false);
  const [sound, setSound] = useState<StickerSound | null>(null);
  const [soundStage, setSoundStage] = useState<CreateState["soundStage"]>("idle");
  const [recordSecs, setRecordSecs] = useState(0);
  const run = useRef(0);
  const recordTimer = useRef<ReturnType<typeof setInterval> | null>(null);

  const stopTimer = () => {
    if (recordTimer.current) clearInterval(recordTimer.current);
    recordTimer.current = null;
  };

  const reset = () => {
    run.current++;
    stopTimer();
    if (soundStage === "recording") void pickerBackend.api.voiceStopKeep().catch(() => undefined);
    if (preview?.startsWith("blob:")) URL.revokeObjectURL(preview);
    setStage("idle");
    setPath(null);
    setPreview(null);
    setVideo(false);
    setSound(null);
    setSoundStage("idle");
    setRecordSecs(0);
  };

  /** Converte o arquivo escolhido/gravado no som da figurinha (corta em 10 s). `quiet`: vídeo sem som não é erro. */
  const loadSound = async (source: string, quiet = false) => {
    setSoundStage("preparing");
    try {
      const note = await pickerBackend.api.prepareStickerSound(source);
      setSound({ path: note.path, durationSecs: note.durationSecs });
    } catch (e) {
      if (quiet) toast("O vídeo não tem som; a figurinha vai sem som (dá para escolher ou gravar um).");
      else toast.error(`Não foi possível usar esse som: ${msg(e)}`);
    } finally {
      setSoundStage("idle");
    }
  };

  const stopRecording = () => {
    stopTimer();
    void pickerBackend.api.voiceStopKeep().then(
      (note) => (note ? loadSound(note.path) : setSoundStage("idle")),
      (e: unknown) => {
        toast.error(`A gravação falhou: ${msg(e)}`);
        setSoundStage("idle");
      },
    );
  };

  return {
    stage,
    path,
    preview,
    video,
    sound,
    soundStage,
    recordSecs,
    start() {
      if (stage !== "idle") return;
      const id = ++run.current;
      setStage("choosing");
      void (async () => {
        try {
          const chosen = await chooseSource();
          if (id !== run.current) return;
          if (!chosen) return void setStage("idle");
          setStage("converting");
          setVideo(chosen.video);
          setPreview(chosen.preview);
          const out = chosen.video ? await pickerBackend.api.createVideoSticker(chosen.path) : await pickerBackend.api.createSticker(chosen.path);
          if (id !== run.current) return;
          const url = await fileUrl(out);
          setPath(out);
          if (url) setPreview(url);
          setStage("preview");
          // O vídeo já traz o som: entra sozinho (dá para remover ou trocar).
          if (chosen.video) void loadSound(chosen.path, true);
        } catch (e) {
          if (id !== run.current) return;
          toast.error(`Não foi possível criar a figurinha: ${msg(e)}`);
          reset();
        }
      })();
    },
    cancel: reset,
    send() {
      if (!path || stage !== "preview" || soundStage !== "idle") return;
      setStage("sending");
      const sending = sound ? pickerBackend.api.sendSoundSticker(chat, path, sound.path) : pickerBackend.api.sendMedia(chat, path, "sticker", null);
      sending.then(
        () => {
          reset();
          onDone();
        },
        (e: unknown) => {
          toast.error(`Não foi possível enviar a figurinha: ${msg(e)}`);
          setStage("preview");
        },
      );
    },
    chooseSound() {
      if (soundStage !== "idle") return;
      void chooseSoundFile().then(
        (file) => (file ? loadSound(file) : undefined),
        (e: unknown) => toast.error(`Não foi possível escolher o som: ${msg(e)}`),
      );
    },
    startRecording() {
      if (soundStage !== "idle") return;
      setSoundStage("recording");
      setRecordSecs(0);
      pickerBackend.api.voiceStart().then(
        () => {
          const started = Date.now();
          recordTimer.current = setInterval(() => {
            const secs = Math.floor((Date.now() - started) / 1000);
            setRecordSecs(secs);
            if (secs >= SOUND_MAX_SECS) stopRecording();
          }, 250);
        },
        (e: unknown) => {
          toast.error(`Não foi possível gravar: ${msg(e)}`);
          setSoundStage("idle");
        },
      );
    },
    stopRecording,
    playSound() {
      if (sound) void pickerBackend.api.audioPlay(sound.path).catch((e: unknown) => toast.error(`Não foi possível tocar o som: ${msg(e)}`));
    },
    removeSound() {
      setSound(null);
    },
  };
}

export function CreateStickerDialog({ state }: { state: CreateState }) {
  const open = state.stage === "converting" || state.stage === "preview" || state.stage === "sending";
  const busy = state.stage === "sending";
  return (
    <Modal
      open={open}
      onClose={state.cancel}
      title="Nova figurinha"
      icon={IconSticker}
      width={380}
      locked={busy}
      footer={
        <>
          <Button variant="ghost" onClick={state.cancel} disabled={busy}>
            Cancelar
          </Button>
          <Button variant="primary" icon={IconSend} onClick={state.send} loading={busy} disabled={state.stage !== "preview" || state.soundStage !== "idle"} data-autofocus>
            Enviar
          </Button>
        </>
      }
    >
      <div className="fz-xp-preview">
        {state.preview ? <img src={state.preview} alt="Prévia da figurinha" draggable={false} /> : null}
        {state.stage === "converting" && (
          <span className="fz-xp-preview-busy">
            <Spinner />
            {state.video ? "Convertendo o vídeo…" : "Convertendo…"}
          </span>
        )}
        {state.sound && (
          <span className="fz-xp-preview-sound" aria-hidden>
            <IconUnmuted size={18} />
          </span>
        )}
      </div>
      <div className="fz-xp-soundbar" aria-label="Som da figurinha">
        {state.soundStage === "recording" ? (
          <Button variant="secondary" icon={IconStopRecording} onClick={state.stopRecording}>
            Parar · 0:{String(state.recordSecs).padStart(2, "0")} / 0:{SOUND_MAX_SECS}
          </Button>
        ) : state.soundStage === "preparing" ? (
          <span className="flex items-center gap-2 text-[13px] text-muted">
            <Spinner size={16} />
            Preparando o som…
          </span>
        ) : state.sound ? (
          <>
            <Button variant="secondary" icon={IconPlay} onClick={state.playSound} disabled={busy}>
              Ouvir · 0:{String(state.sound.durationSecs).padStart(2, "0")}
            </Button>
            <Button variant="ghost" icon={IconDelete} onClick={state.removeSound} disabled={busy}>
              Remover som
            </Button>
          </>
        ) : (
          <>
            <Button variant="secondary" icon={IconAudio} onClick={state.chooseSound} disabled={state.stage !== "preview"}>
              Escolher som
            </Button>
            <Button variant="secondary" icon={IconMic} onClick={state.startRecording} disabled={state.stage !== "preview"}>
              Gravar
            </Button>
          </>
        )}
      </div>
      <p className="mt-3 text-center text-[13px] text-muted">
        {state.video
          ? `O vídeo vira figurinha animada (os primeiros ${SOUND_MAX_SECS} s, até 500 KB) e o som dele já vem junto; dá para trocar ou remover.`
          : `A imagem vira figurinha (WebP 512 × 512). O som é opcional: um áudio, o som de um vídeo ou uma gravação, até ${SOUND_MAX_SECS} s.`}{" "}
        Quem receber toca no ícone para ouvir.
      </p>
    </Modal>
  );
}