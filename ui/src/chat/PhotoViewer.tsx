/**
 * Foto de perfil ou do grupo ampliada (clique na foto em "Dados do contato/grupo").
 *
 *   openPhoto({ jid, title, url, group })   // url = a miniatura, mostrada enquanto a grande chega
 *
 * A foto em tamanho cheio vem do backend (`fetchFullAvatar`); sem ela (privacidade, sem
 * conexão), fica a miniatura.
 */
import { useEffect, useState } from "react";
import { create } from "zustand";
import { AnimatePresence, motion } from "motion/react";
import { Avatar, IconButton, Spinner } from "@/components";
import { IconClose } from "@/icons";
import { errorMessage } from "@/lib/ipc";
import type { Jid } from "@/lib/types";
import { backend } from "./backend";

interface Photo {
  jid: Jid;
  title: string;
  /** Miniatura já carregada; `null` = sem foto conhecida. */
  url: string | null;
  /** Grupo em comum, para a foto de quem não está na agenda. */
  group?: Jid | null;
}

const usePhoto = create<{ photo: Photo | null }>(() => ({ photo: null }));
export const openPhoto = (photo: Photo) => usePhoto.setState({ photo });
const closePhoto = () => usePhoto.setState({ photo: null });

export function PhotoViewer() {
  const photo = usePhoto((s) => s.photo);
  return <AnimatePresence>{photo && <PhotoBody key={photo.jid} photo={photo} />}</AnimatePresence>;
}

function PhotoBody({ photo }: { photo: Photo }) {
  const [full, setFull] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [failed, setFailed] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    backend.api.fetchFullAvatar(photo.jid, photo.group ?? null).then(
      (url) => {
        if (!alive) return;
        setFull(url);
        setLoading(false);
      },
      (e: unknown) => {
        if (!alive) return;
        setFailed(errorMessage(e));
        setLoading(false);
      },
    );
    return () => {
      alive = false;
    };
  }, [photo.jid, photo.group]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") closePhoto();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const src = full ?? photo.url;
  return (
    <motion.div
      className="fz-photo-viewer"
      role="dialog"
      aria-label={`Foto de ${photo.title}`}
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.15 }}
      onClick={closePhoto}
    >
      <div className="fz-photo-viewer-head" onClick={(e) => e.stopPropagation()}>
        <Avatar url={photo.url} name={photo.title} jid={photo.jid} size={36} />
        <span className="min-w-0 flex-1 truncate text-[15px] text-white">{photo.title}</span>
        {loading && <Spinner size={18} className="text-white/80" />}
        <IconButton icon={IconClose} label="Fechar (Esc)" size={40} onClick={closePhoto} className="text-white" />
      </div>
      <div className="fz-photo-viewer-body">
        {src ? (
          <motion.img
            key={src}
            src={src}
            alt={`Foto de ${photo.title}`}
            draggable={false}
            onClick={(e) => e.stopPropagation()}
            initial={{ scale: 0.96, opacity: 0.6 }}
            animate={{ scale: 1, opacity: 1 }}
            transition={{ duration: 0.18 }}
          />
        ) : (
          !loading && <div className="text-[15px] text-white/75">{failed ? `Não deu para carregar a foto. ${failed}` : "Sem foto de perfil, ou ela é visível só para os contatos dessa pessoa."}</div>
        )}
      </div>
    </motion.div>
  );
}
