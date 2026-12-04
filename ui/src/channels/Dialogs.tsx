// Diálogos da seção Canais: "Descobrir mais" (diretório + link) e "Criar canal".
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/Button";
import { Modal } from "@/components/Modal";
import { Spinner } from "@/components/Spinner";
import { TextField } from "@/components/controls";
import { IconCamera, IconChannel, IconClose, IconLink, IconSearch } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { ChannelInfo, Jid } from "@/lib/types";
import { pickMedia, section, type PickedFile } from "@/status/backend";
import { DirectoryRow } from "./parts";

export type SearchState =
  | { status: "idle" }
  | { status: "loading"; query: string }
  | { status: "done"; query: string; results: ChannelInfo[] }
  | { status: "error"; query: string; message: string };

/** Busca no diretório com espera de digitação e descarte de respostas fora de ordem. */
export function useDirectorySearch(query: string, minLength = 3, delayMs = 350): SearchState {
  const [state, setState] = useState<SearchState>({ status: "idle" });
  const seq = useRef(0);
  useEffect(() => {
    const q = query.trim();
    const id = ++seq.current;
    if (q.length < minLength) {
      setState({ status: "idle" });
      return;
    }
    setState({ status: "loading", query: q });
    const t = setTimeout(() => {
      section()
        .api.searchChannels(q)
        .then((results) => id === seq.current && setState({ status: "done", query: q, results }))
        .catch((e) => id === seq.current && setState({ status: "error", query: q, message: errorMessage(e) }));
    }, delayMs);
    return () => clearTimeout(t);
  }, [query, minLength, delayMs]);
  return state;
}

export function SearchResults({
  state,
  followed,
  onOpen,
  emptyText = "Nenhum canal encontrado",
}: {
  state: SearchState;
  followed: ReadonlySet<Jid>;
  onOpen: (info: ChannelInfo) => void;
  emptyText?: string;
}) {
  if (state.status === "idle") return null;
  if (state.status === "loading")
    return (
      <div className="flex justify-center py-6 text-muted">
        <Spinner size={20} label="Buscando canais" />
      </div>
    );
  if (state.status === "error")
    return (
      <div className="mx-5 my-4 rounded-xl bg-surface px-4 py-3 text-[13.5px] text-muted" role="alert">
        <div className="text-fg">Não foi possível buscar canais</div>
        <div className="mt-0.5 text-[12.5px]">{state.message}</div>
      </div>
    );
  const list = state.results.filter((r) => !followed.has(r.jid));
  if (!list.length) return <div className="px-5 py-5 text-center text-[13.5px] text-muted">{emptyText}</div>;
  return (
    <div role="list">
      {list.map((info) => (
        <DirectoryRow key={info.jid} info={info} followed={false} onOpen={onOpen} />
      ))}
    </div>
  );
}

export function DiscoverDialog({
  open,
  onClose,
  followed,
  featured,
  onOpenInfo,
}: {
  open: boolean;
  onClose: () => void;
  followed: ReadonlySet<Jid>;
  featured: ChannelInfo[];
  onOpenInfo: (info: ChannelInfo) => void;
}) {
  const [query, setQuery] = useState("");
  const [link, setLink] = useState("");
  const [linkBusy, setLinkBusy] = useState(false);
  const [linkError, setLinkError] = useState<string | null>(null);
  const state = useDirectorySearch(query, 2);
  useEffect(() => {
    if (!open) {
      setQuery("");
      setLink("");
      setLinkError(null);
    }
  }, [open]);

  const openLink = async () => {
    if (!link.trim()) return;
    setLinkBusy(true);
    setLinkError(null);
    try {
      const info = await section().api.channelFromLink(link.trim());
      onOpenInfo(info);
    } catch (e) {
      setLinkError(errorMessage(e));
    } finally {
      setLinkBusy(false);
    }
  };

  const shown = featured.filter((f) => !followed.has(f.jid));

  return (
    <Modal open={open} onClose={onClose} title="Descobrir canais" icon={IconChannel} width={520} bodyClassName="px-0! pb-3!" footer={
      <div className="-mx-6 w-[calc(100%+3rem)] border-t border-divider px-6 pt-4">
        <label htmlFor="fz-ch-link" className="mb-2 block text-[13.5px] text-muted">
          Colar link do canal
        </label>
        <div className="flex gap-2">
          <TextField
            id="fz-ch-link"
            value={link}
            onChange={(v) => {
              setLink(v);
              setLinkError(null);
            }}
            icon={IconLink}
            placeholder="https://whatsapp.com/channel/…"
            className="flex-1"
            onKeyDown={(e) => {
              if (e.key === "Enter") void openLink();
            }}
          />
          <Button variant="primary" loading={linkBusy} disabled={!link.trim()} onClick={() => void openLink()}>
            Abrir
          </Button>
        </div>
        {linkError && (
          <div role="alert" className="mt-2 text-[13px] text-danger">
            {linkError}
          </div>
        )}
      </div>
    }>
      <div className="sticky top-0 z-10 bg-panel px-6 pb-2">
        <TextField value={query} onChange={setQuery} onClear={() => setQuery("")} icon={IconSearch} placeholder="Pesquisar no diretório" aria-label="Pesquisar no diretório de canais" data-autofocus />
      </div>
      <div className="min-h-[200px]">
        {state.status === "idle" ? (
          shown.length > 0 && (
            <>
              <div className="px-6 pt-2 pb-1 text-[12.5px] font-medium tracking-wide text-muted uppercase">Em destaque</div>
              <div role="list">
                {shown.map((info) => (
                  <DirectoryRow key={info.jid} info={info} followed={false} onOpen={onOpenInfo} />
                ))}
              </div>
            </>
          )
        ) : (
          <SearchResults state={state} followed={followed} onOpen={onOpenInfo} />
        )}
      </div>
    </Modal>
  );
}

export function CreateChannelDialog({ open, onClose, onCreated }: { open: boolean; onClose: () => void; onCreated: (info: ChannelInfo) => void }) {
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [photo, setPhoto] = useState<PickedFile | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!open) {
      setName("");
      setDescription("");
      setPhoto(null);
      setBusy(false);
    }
  }, [open]);

  const choosePhoto = async () => {
    try {
      const f = await pickMedia("image");
      if (f) setPhoto(f);
    } catch (e) {
      toast.error("Não foi possível abrir a imagem", { description: errorMessage(e) });
    }
  };

  const submit = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    try {
      const info = await section().api.createChannel(name.trim(), description.trim() || null, photo?.path ?? null);
      toast.success("Canal criado");
      onCreated(info);
    } catch (e) {
      toast.error("Não foi possível criar o canal", { description: errorMessage(e) });
      setBusy(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      locked={busy}
      title="Criar canal"
      description="Compartilhe atualizações com quem quiser seguir. Os seguidores não veem seu número."
      width={460}
      footer={
        <>
          <Button variant="secondary" onClick={onClose} disabled={busy}>
            Cancelar
          </Button>
          <Button variant="primary" loading={busy} disabled={!name.trim()} onClick={() => void submit()}>
            Criar canal
          </Button>
        </>
      }
    >
      <div className="flex flex-col items-center gap-2 pt-2">
        <button
          type="button"
          onClick={() => void choosePhoto()}
          aria-label={photo ? "Trocar foto do canal" : "Adicionar foto do canal"}
          className="group relative flex h-[104px] w-[104px] items-center justify-center overflow-hidden rounded-full bg-surface text-muted transition-colors hover:bg-surface-hover"
        >
          {photo ? <img src={photo.url} alt="" className="h-full w-full object-cover" /> : <IconCamera size={34} strokeWidth={1.5} />}
          <span className="absolute inset-x-0 bottom-0 bg-black/55 py-1 text-[11.5px] text-white opacity-0 transition-opacity group-hover:opacity-100">{photo ? "Trocar" : "Adicionar foto"}</span>
        </button>
        {photo && (
          <button type="button" className="inline-flex items-center gap-1 text-[12.5px] text-muted hover:text-fg" onClick={() => setPhoto(null)}>
            <IconClose size={13} /> Remover foto
          </button>
        )}
      </div>
      <div className="mt-4 space-y-3">
        <div>
          <label htmlFor="fz-ch-name" className="mb-1.5 flex justify-between text-[13px] text-muted">
            <span>Nome do canal</span>
            <span className="tabular-nums">{[...name].length}/100</span>
          </label>
          <TextField id="fz-ch-name" value={name} onChange={(v) => setName([...v].slice(0, 100).join(""))} placeholder="Ex.: Notícias do bairro" data-autofocus onKeyDown={(e) => e.key === "Enter" && void submit()} />
        </div>
        <div>
          <label htmlFor="fz-ch-desc" className="mb-1.5 block text-[13px] text-muted">
            Descrição <span className="opacity-70">(opcional)</span>
          </label>
          <textarea
            id="fz-ch-desc"
            value={description}
            onChange={(e) => setDescription(e.target.value.slice(0, 2048))}
            rows={3}
            placeholder="Conte do que se trata o canal"
            className="w-full resize-none rounded-lg bg-surface px-3 py-2 text-sm text-fg outline-none placeholder:text-muted focus:ring-2 focus:ring-accent/70"
          />
        </div>
      </div>
    </Modal>
  );
}
