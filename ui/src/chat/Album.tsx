// Álbum: fotos/vídeos seguidos do mesmo remetente numa bolha só (a heurística fica em `rows.ts`).
// 2–3 itens lado a lado; 4 ou mais numa grade 2×2, com "+N" escurecido na 4ª célula, que abre
// a galeria do álbum (seleção, baixar, apagar para mim, mostrar na pasta).
import { memo, useMemo, useState, type ReactNode } from "react";
import { create } from "zustand";
import { toast } from "sonner";
import { IconCheck, IconDelete, IconDownload, IconFolder, IconImage, IconRefresh, IconSelect, IconVideo } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Message } from "@/lib/types";
import { backend } from "./backend";
import { openMessageMenu } from "./ContextMenu";
import { openViewer } from "./ImageViewer";
import { duration } from "./labels";
import { isLoadableSrc, revealFile, SafeImg, useDownload } from "./Media";
import { download, dropMessages, ensureDownloaded, useChatStore } from "./store";
import { Button, ConfirmModal, Modal, Spinner } from "@/components";
import { cx } from "./ui";

export const ALBUM_W = 330;
const GAP = 2;

const mediaOf = (m: Message) => (m.content.type === "media" ? m.content.media : null);

/** Legenda do álbum: a do último item que tiver uma. */
export function albumCaption(items: readonly Message[]): string | null {
  for (let i = items.length - 1; i >= 0; i--) {
    const c = mediaOf(items[i]!)?.caption?.trim();
    if (c) return c;
  }
  return null;
}

/** Altura da grade (a linha do tempo estima por ela). */
export function albumHeight(count: number): number {
  const cell = (ALBUM_W - GAP) / 2;
  return count <= 2 ? cell : cell * 2 + GAP;
}

const useAlbum = create<{ ids: string[] | null }>(() => ({ ids: null }));
export const openAlbum = (ids: string[]) => useAlbum.setState({ ids });

function Cell({ message, more, onOpen }: { message: Message; more?: number; onOpen: () => void }) {
  const media = mediaOf(message)!;
  const dl = useDownload(message);
  const src = isLoadableSrc(media.localUrl) && (media.kind === "image" || media.mime === "image/gif") ? media.localUrl : media.thumbnail;
  const local = !!media.localUrl;
  return (
    <button
      type="button"
      className="fz-album-cell"
      aria-label={more ? `Ver mais ${more} itens do álbum` : media.kind === "video" ? "Abrir vídeo" : "Abrir foto"}
      onClick={onOpen}
      onContextMenu={(e) => {
        // O menu age sobre o item clicado, não sobre o álbum inteiro.
        e.preventDefault();
        e.stopPropagation();
        openMessageMenu(message.key.id, { x: e.clientX, y: e.clientY });
      }}
    >
      <SafeImg
        src={src}
        alt=""
        loading="lazy"
        className={cx("fz-album-img", !local && "is-thumb")}
        fallback={<span className="fz-album-empty">{media.kind === "video" ? <IconVideo size={30} /> : <IconImage size={30} />}</span>}
      />
      {media.kind === "video" && !more && (
        <span className="fz-album-badge">
          <IconVideo size={13} />
          {media.durationSecs ? duration(media.durationSecs) : ""}
        </span>
      )}
      {!local && !more && (
        <span className="fz-album-dl" title={dl?.state === "failed" ? dl.message : "Não baixada"}>
          {dl?.state === "loading" ? <Spinner size={16} /> : dl?.state === "failed" ? <IconRefresh size={14} /> : <IconDownload size={14} />}
        </span>
      )}
      {more ? <span className="fz-album-more">+{more}</span> : null}
    </button>
  );
}

/** Grade do álbum na bolha; `overlay` = hora e tiques do último item, no canto inferior direito. */
export const AlbumGrid = memo(function AlbumGrid({ items, overlay }: { items: readonly Message[]; overlay?: ReactNode }) {
  const shown = items.slice(0, 4);
  const extra = items.length - 4;
  const ids = items.map((m) => m.key.id);
  return (
    <div className={cx("fz-album", `is-${Math.min(4, items.length)}`)} style={{ width: ALBUM_W, height: albumHeight(items.length) }}>
      {shown.map((m, i) => {
        const more = i === 3 && extra > 0 ? extra : undefined;
        return <Cell key={m.key.id} message={m} more={more} onOpen={() => (more ? openAlbum(ids) : openViewer(m.key.id))} />;
      })}
      {overlay && <span className="fz-media-meta">{overlay}</span>}
    </div>
  );
});

/** Galeria de um álbum (clique no "+N"). Montada uma vez pelo `ChatView`. */
export function AlbumDialog() {
  const ids = useAlbum((s) => s.ids);
  const messages = useChatStore((s) => s.messages);
  const items = useMemo(() => {
    if (!ids) return [];
    const set = new Set(ids);
    return messages.filter((m) => set.has(m.key.id) && m.content.type === "media");
  }, [ids, messages]);
  const close = () => useAlbum.setState({ ids: null });
  return <AlbumBody key={ids?.join(",") ?? "none"} open={!!ids && items.length > 0} items={items} onClose={close} />;
}

function AlbumBody({ open, items, onClose }: { open: boolean; items: Message[]; onClose: () => void }) {
  const [selecting, setSelecting] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(() => new Set());
  const [confirm, setConfirm] = useState(false);
  const [busy, setBusy] = useState(false);
  const chosen = items.filter((m) => picked.has(m.key.id));
  const missing = (list: Message[]) => list.filter((m) => !mediaOf(m)?.localUrl);
  const single = chosen.length === 1 ? mediaOf(chosen[0]!) : null;

  const toggle = (id: string) =>
    setPicked((p) => {
      const n = new Set(p);
      if (n.has(id)) n.delete(id);
      else n.add(id);
      return n;
    });
  const all = picked.size === items.length && items.length > 0;
  const downloadList = (list: Message[]) => {
    for (const m of missing(list)) void download(m.key);
  };
  const remove = async () => {
    setBusy(true);
    try {
      await backend.api.deleteForMe(chosen.map((m) => m.key));
      dropMessages(chosen.map((m) => m.key.id));
      toast.success(chosen.length === 1 ? "Mensagem apagada para você" : `${chosen.length} mensagens apagadas para você`);
      setPicked(new Set());
      setConfirm(false);
    } catch (e) {
      toast.error("Não deu para apagar", { description: errorMessage(e) });
    } finally {
      setBusy(false);
    }
  };

  const footer = selecting ? (
    <div className="flex w-full flex-wrap items-center gap-2">
      <span className="mr-auto text-[13.5px] text-muted">{picked.size ? `${picked.size} selecionado${picked.size > 1 ? "s" : ""}` : "Nenhum selecionado"}</span>
      <Button size="sm" variant="ghost" onClick={() => setPicked(all ? new Set() : new Set(items.map((m) => m.key.id)))}>
        {all ? "Limpar seleção" : "Selecionar tudo"}
      </Button>
      <Button size="sm" variant="secondary" icon={IconDownload} disabled={!missing(chosen).length} onClick={() => downloadList(chosen)}>
        Baixar
      </Button>
      {single?.localPath && (
        <Button size="sm" variant="secondary" icon={IconFolder} onClick={() => revealFile(single.localPath!)}>
          Mostrar na pasta
        </Button>
      )}
      <Button size="sm" variant="danger" icon={IconDelete} disabled={!chosen.length} onClick={() => setConfirm(true)}>
        Apagar para mim
      </Button>
    </div>
  ) : (
    <div className="flex w-full items-center gap-2">
      <Button size="sm" variant="ghost" icon={IconSelect} onClick={() => setSelecting(true)}>
        Selecionar
      </Button>
      <span className="mr-auto" />
      <Button size="sm" variant="secondary" icon={IconDownload} disabled={!missing(items).length} onClick={() => downloadList(items)}>
        Baixar tudo
      </Button>
      <Button size="sm" variant="primary" onClick={onClose}>
        Fechar
      </Button>
    </div>
  );

  return (
    <>
      <Modal open={open} onClose={onClose} title="Álbum" description={`${items.length} itens`} icon={IconImage} width={720} footer={footer}>
        <div className="fz-album-sheet">
          {items.map((m) => {
            const on = picked.has(m.key.id);
            return (
              <SheetItem
                key={m.key.id}
                message={m}
                selecting={selecting}
                selected={on}
                onClick={() => {
                  if (selecting) toggle(m.key.id);
                  else {
                    onClose();
                    openViewer(m.key.id);
                  }
                }}
              />
            );
          })}
        </div>
      </Modal>
      <ConfirmModal
        open={confirm}
        onClose={() => setConfirm(false)}
        onConfirm={() => void remove()}
        loading={busy}
        title={chosen.length === 1 ? "Apagar esta mídia para você?" : `Apagar ${chosen.length} mídias para você?`}
        description="Somem só deste aparelho e dos aparelhos vinculados; quem recebeu continua vendo."
        confirmLabel="Apagar para mim"
        icon={IconDelete}
        danger
      />
    </>
  );
}

function SheetItem({ message, selecting, selected, onClick }: { message: Message; selecting: boolean; selected: boolean; onClick: () => void }) {
  const media = mediaOf(message)!;
  const dl = useDownload(message);
  const local = isLoadableSrc(media.localUrl) && (media.kind === "image" || media.mime === "image/gif") ? media.localUrl : null;
  return (
    <button type="button" className={cx("fz-album-sheet-item", selected && "is-selected")} onClick={onClick} aria-pressed={selecting ? selected : undefined} aria-label={media.kind === "video" ? "Vídeo" : "Foto"}>
      <SafeImg
        src={local ?? media.thumbnail}
        alt=""
        loading="lazy"
        className={cx("fz-album-img", !media.localUrl && "is-thumb")}
        fallback={<span className="fz-album-empty">{media.kind === "video" ? <IconVideo size={34} /> : <IconImage size={34} />}</span>}
      />
      {media.kind === "video" && (
        <span className="fz-album-badge">
          <IconVideo size={13} />
          {media.durationSecs ? duration(media.durationSecs) : ""}
        </span>
      )}
      {!media.localUrl && (
        <span
          className="fz-album-dl"
          role="button"
          tabIndex={-1}
          title="Baixar"
          onClick={(e) => {
            e.stopPropagation();
            ensureDownloaded(message.key, true);
          }}
        >
          {dl?.state === "loading" ? <Spinner size={16} /> : dl?.state === "failed" ? <IconRefresh size={14} /> : <IconDownload size={14} />}
        </span>
      )}
      {selecting && <span className={cx("fz-album-check", selected && "is-on")}>{selected && <IconCheck size={14} strokeWidth={3} />}</span>}
    </button>
  );
}
