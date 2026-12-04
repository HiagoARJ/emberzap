/**
 * Configurações no painel da esquerda, como no WhatsApp Desktop: o nome do perfil como título,
 * busca "Pesquisar" e a lista de seções (ícone + título + subtítulo). Escolher uma seção troca o
 * painel pela página dela, com voltar (Esc também volta).
 *
 *   useUi.getState().openSettings("privacidade")   // abre direto numa página
 */
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useState, type ComponentType } from "react";
import { Avatar } from "@/components/Avatar";
import { viewSwap } from "@/components/motion";
import {
  IconCall,
  IconChats,
  IconHelp,
  IconKey,
  IconKeyboard,
  IconLinkedDevice,
  IconLock,
  IconNotifications,
  IconSearch,
  IconStorage,
  IconUser,
  type IconComponent,
} from "@/icons";
import { normalizeText } from "@/lib/format";
import { PanelBody, PanelHeader } from "@/sidebar/PanelHeader";
import { useConnection } from "@/stores/connection";
import { useProfile } from "@/stores/profile";
import { useUi, type SettingsPage } from "@/stores/ui";
import { AccountPage, ChatsPage, GeneralPage, HelpPage, NotificationsPage, ShortcutsPage, VideoVoicePage } from "./pages";
import { StoragePage } from "./AutoDownload";
import { NavRow } from "./parts";
import { PrivacyPage } from "./PrivacyPage";
import { ProfilePage } from "./ProfilePage";

interface Entry {
  page: SettingsPage;
  title: string;
  subtitle: string;
  icon: IconComponent;
  /** Palavras extras para a busca (o que tem dentro da página). */
  keywords: string;
  Page: ComponentType;
}

export const SETTINGS_ENTRIES: Entry[] = [
  { page: "geral", title: "Geral", subtitle: "Iniciar e fechar", icon: IconLinkedDevice, keywords: "windows bandeja minimizado mica acrilico efeito janela", Page: GeneralPage },
  { page: "perfil", title: "Perfil", subtitle: "Nome, foto do perfil, recado", icon: IconUser, keywords: "nome foto recado telefone numero", Page: ProfilePage },
  { page: "conta", title: "Conta", subtitle: "Notificações de segurança, dados da conta", icon: IconKey, keywords: "seguranca numero sair desconectar aparelho", Page: AccountPage },
  { page: "privacidade", title: "Privacidade", subtitle: "Contatos bloqueados, mensagens temporárias", icon: IconLock, keywords: "visto por ultimo online foto recado grupos confirmacao leitura bloqueados temporarias", Page: PrivacyPage },
  { page: "conversas", title: "Conversas", subtitle: "Tema, papel de parede, configurações de conversas", icon: IconChats, keywords: "tema escuro claro papel de parede fundo enter enviar icone programa personalizacao", Page: ChatsPage },
  { page: "video-voz", title: "Vídeo e voz", subtitle: "Microfone e alto-falantes", icon: IconCall, keywords: "audio microfone alto-falante som dispositivo", Page: VideoVoicePage },
  { page: "notificacoes", title: "Notificações", subtitle: "Mensagens, grupos, sons", icon: IconNotifications, keywords: "som previa grupos reacoes avisos", Page: NotificationsPage },
  {
    page: "armazenamento",
    title: "Armazenamento e dados",
    subtitle: "Download automático de mídia",
    icon: IconStorage,
    keywords: "baixar download automatico midia fotos audios videos gifs documentos figurinhas tamanho pasta",
    Page: StoragePage,
  },
  { page: "atalhos", title: "Atalhos do teclado", subtitle: "Ações rápidas", icon: IconKeyboard, keywords: "teclado ctrl atalho", Page: ShortcutsPage },
  { page: "ajuda", title: "Ajuda", subtitle: "Sobre, licenças", icon: IconHelp, keywords: "versao sobre licencas creditos nao oficial", Page: HelpPage },
];

function useProfileName(): string {
  const profile = useProfile((s) => s.profile);
  const account = useConnection((s) => s.account);
  return profile?.pushName || account?.pushName || "Configurações";
}

function SectionList() {
  const [q, setQ] = useState("");
  const name = useProfileName();
  const profile = useProfile((s) => s.profile);
  const account = useConnection((s) => s.account);
  const list = useMemo(() => {
    const n = normalizeText(q);
    if (!n) return SETTINGS_ENTRIES;
    return SETTINGS_ENTRIES.filter((e) => normalizeText(`${e.title} ${e.subtitle} ${e.keywords}`).includes(n));
  }, [q]);

  return (
    <>
      <PanelHeader title={name} />
      <div className="shrink-0 px-5 pt-0.5 pb-2">
        <div className="flex h-10 items-center gap-3 rounded-full bg-surface px-4 transition-shadow focus-within:shadow-[inset_0_0_0_2px_var(--accent)]">
          <IconSearch size={20} className="shrink-0 text-placeholder" />
          <input
            value={q}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && q && (e.stopPropagation(), setQ(""))}
            placeholder="Pesquisar"
            aria-label="Pesquisar nas configurações"
            spellCheck={false}
            className="h-full min-w-0 flex-1 bg-transparent text-[15px] text-fg outline-none placeholder:text-placeholder"
          />
        </div>
      </div>
      <PanelBody className="pb-3">
        {!q && (
          <button
            type="button"
            onClick={() => useUi.getState().setSettingsPage("perfil")}
            className="mx-[10px] mb-1 flex w-[calc(100%-20px)] items-center gap-4 rounded-[10px] px-[14px] py-3 text-left hover:bg-row-hover"
          >
            <Avatar jid={profile?.jid ?? account?.jid ?? "eu"} name={name} url={profile?.avatarUrl ?? null} size={56} />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-[17px] text-fg">{name}</span>
              <span className="block truncate text-[13.5px] text-muted">{profile?.about || "Disponível"}</span>
            </span>
          </button>
        )}
        {list.map((e) => (
          <NavRow key={e.page} icon={e.icon} title={e.title} subtitle={e.subtitle} onClick={() => useUi.getState().setSettingsPage(e.page)} />
        ))}
        {list.length === 0 && <div className="px-6 pt-8 text-center text-[14px] text-muted">Nada encontrado para “{q.trim()}”.</div>}
      </PanelBody>
    </>
  );
}

function PageView({ entry, onBack }: { entry: Entry; onBack?: () => void }) {
  useEffect(() => {
    if (!onBack) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || document.querySelector('[aria-modal="true"], [role="menu"]')) return;
      const t = e.target as HTMLElement | null;
      if (t?.closest("main")) return;
      onBack();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onBack]);
  return (
    <>
      <PanelHeader title={entry.title} onBack={onBack} />
      <PanelBody>
        <entry.Page />
      </PanelBody>
    </>
  );
}

export function SettingsPanel() {
  const page = useUi((s) => s.settingsPage);
  const entry = SETTINGS_ENTRIES.find((e) => e.page === page);
  return (
    <AnimatePresence mode="wait" initial={false}>
      <motion.div
        key={entry?.page ?? "list"}
        className="flex min-h-0 flex-1 flex-col"
        initial={{ opacity: 0, x: entry ? 16 : -16 }}
        animate={{ opacity: 1, x: 0 }}
        exit={{ opacity: 0 }}
        transition={viewSwap}
      >
        {entry ? <PageView entry={entry} onBack={() => useUi.getState().setSettingsPage(null)} /> : <SectionList />}
      </motion.div>
    </AnimatePresence>
  );
}

/** Seção "Perfil" do trilho (avatar no rodapé): a mesma página, sem voltar. */
export function ProfilePanel() {
  return <PageView entry={SETTINGS_ENTRIES[1]!} />;
}
