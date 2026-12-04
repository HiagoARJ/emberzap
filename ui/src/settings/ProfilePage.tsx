/**
 * Perfil: foto grande (trocar / remover), nome (`pushName`), recado e número. Nome, recado e foto
 * são sincronizados com o WhatsApp (`setPushName`, `setAbout`, `setProfilePicture`).
 */
import { useEffect, useRef, useState } from "react";
import { Avatar } from "@/components/Avatar";
import { IconButton } from "@/components/Button";
import { Menu } from "@/components/Menu";
import { Spinner } from "@/components/Spinner";
import { IconCamera, IconCheck, IconDelete, IconEdit, IconImagePlus, IconInfo, IconPhoneDevice, IconUser } from "@/icons";
import { phoneFromJid } from "@/lib/format";
import { api } from "@/lib/ipc";
import { useConnection } from "@/stores/connection";
import { reportError } from "@/stores/notify";
import { useProfile } from "@/stores/profile";
import { pickImage } from "./files";

function EditableField({
  icon: Icon,
  label,
  value,
  placeholder,
  max,
  hint,
  onSave,
}: {
  icon: typeof IconUser;
  label: string;
  value: string;
  placeholder: string;
  max: number;
  hint?: string;
  onSave: (v: string) => Promise<void>;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!editing) setDraft(value);
  }, [value, editing]);
  useEffect(() => {
    if (editing) input.current?.focus();
  }, [editing]);

  const save = async () => {
    const v = draft.trim();
    if (v === value.trim()) return setEditing(false);
    setBusy(true);
    try {
      await onSave(v);
      setEditing(false);
    } catch (e) {
      reportError("profile", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex gap-[18px] px-6 py-3">
      <Icon size={22} strokeWidth={1.6} className="mt-[27px] shrink-0 text-muted" />
      <div className="min-w-0 flex-1">
        <div className="text-[13px] text-muted">{label}</div>
        {editing ? (
          <div className="mt-1 flex items-center gap-2 border-b-2 border-accent pb-1">
            <input
              ref={input}
              value={draft}
              maxLength={max}
              placeholder={placeholder}
              onChange={(e) => setDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void save();
                if (e.key === "Escape") {
                  e.stopPropagation();
                  setEditing(false);
                }
              }}
              className="min-w-0 flex-1 bg-transparent text-[16px] text-fg outline-none"
            />
            <span className="text-[12px] text-muted tabular-nums">{max - draft.length}</span>
            {busy ? <Spinner size={16} /> : <IconButton icon={IconCheck} label="Salvar" size={30} onClick={() => void save()} className="text-accent" />}
          </div>
        ) : (
          <div className="mt-1 flex items-center gap-2">
            <span className="selectable min-w-0 flex-1 text-[16px] break-words text-fg">{value || <span className="text-muted">{placeholder}</span>}</span>
            <IconButton icon={IconEdit} label={`Editar ${label.toLowerCase()}`} size={30} iconSize={18} onClick={() => setEditing(true)} />
          </div>
        )}
        {hint && <div className="mt-1.5 text-[12.5px] leading-snug text-muted">{hint}</div>}
      </div>
    </div>
  );
}

export function ProfilePage() {
  const profile = useProfile((s) => s.profile);
  const account = useConnection((s) => s.account);
  const [menu, setMenu] = useState(false);
  const [busy, setBusy] = useState(false);
  const photo = useRef<HTMLButtonElement>(null);
  const jid = profile?.jid ?? account?.jid ?? "";
  const name = profile?.pushName ?? account?.pushName ?? "";

  useEffect(() => {
    void useProfile.getState().load();
  }, []);

  const reload = () => useProfile.getState().load();
  const changePhoto = async () => {
    setBusy(true);
    try {
      const path = await pickImage("Escolher foto do perfil");
      if (!path) return;
      await api.setProfilePicture(path);
      await reload();
    } catch (e) {
      reportError("profile", e);
    } finally {
      setBusy(false);
    }
  };
  const removePhoto = async () => {
    setBusy(true);
    try {
      await api.removeProfilePicture();
      await reload();
    } catch (e) {
      reportError("profile", e);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="pb-6">
      <div className="flex justify-center pt-4 pb-5">
        <button
          ref={photo}
          type="button"
          aria-label="Mudar foto do perfil"
          aria-haspopup="menu"
          onClick={() => setMenu(true)}
          className="group relative overflow-hidden rounded-full"
        >
          <Avatar jid={jid || "eu"} name={name || "Você"} url={profile?.avatarUrl ?? null} size={156} />
          <span className="absolute inset-0 flex flex-col items-center justify-center gap-1.5 bg-black/55 text-[12.5px] text-white uppercase opacity-0 transition-opacity group-hover:opacity-100 group-focus-visible:opacity-100">
            {busy ? <Spinner size={22} /> : <IconCamera size={24} />}
            Mudar foto
          </span>
        </button>
        <Menu
          open={menu}
          onClose={() => setMenu(false)}
          anchor={photo.current}
          align="start"
          width={220}
          label="Foto do perfil"
          items={[
            { label: "Carregar foto", icon: IconImagePlus, onSelect: () => void changePhoto() },
            { label: "Remover foto", icon: IconDelete, danger: true, disabled: !profile?.avatarUrl, onSelect: () => void removePhoto() },
          ]}
        />
      </div>
      <EditableField
        icon={IconUser}
        label="Nome"
        value={name}
        placeholder="Seu nome"
        max={25}
        hint="Este nome fica visível para quem não tem você na agenda."
        onSave={async (v) => {
          await api.setPushName(v);
          await reload();
        }}
      />
      <EditableField
        icon={IconInfo}
        label="Recado"
        value={profile?.about ?? ""}
        placeholder="Disponível"
        max={139}
        onSave={async (v) => {
          await api.setAbout(v);
          await reload();
        }}
      />
      <div className="flex gap-[18px] px-6 py-3">
        <IconPhoneDevice size={22} strokeWidth={1.6} className="mt-[27px] shrink-0 text-muted" />
        <div className="min-w-0 flex-1">
          <div className="text-[13px] text-muted">Telefone</div>
          <div className="selectable mt-1 text-[16px] text-fg">{phoneFromJid(jid) ?? (jid || "—")}</div>
        </div>
      </div>
    </div>
  );
}
