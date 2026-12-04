/**
 * Páginas das configurações (exceto Perfil e Privacidade, que têm arquivo próprio). Cada mudança
 * grava na hora (`useSettings.update`); se falhar, a store desfaz e mostra o erro.
 */
import { useEffect, useState } from "react";
import { Button } from "@/components/Button";
import { Segmented } from "@/components/controls";
import { Modal } from "@/components/Modal";
import { Spinner } from "@/components/Spinner";
import {
  IconCall,
  IconExternal,
  IconFolder,
  IconInfo,
  IconLock,
  IconLogout,
  IconThemeDark,
  IconThemeLight,
  IconThemeSystem,
  IconVoiceNote,
  IconWallpaper,
  IconWarning,
} from "@/icons";
import { phoneFromJid } from "@/lib/format";
import { api } from "@/lib/ipc";
import type { AudioDevices, ThemeMode, WindowEffect } from "@/lib/types";
import { useConnection } from "@/stores/connection";
import { reportError } from "@/stores/notify";
import { useSettings } from "@/stores/settings";
import { useUi } from "@/stores/ui";
import { Divider, Group, InfoRow, NavRow, Note, StackRow, ToggleRow } from "./parts";
import { AppIconSettings, ChatBackgroundSettings } from "./Personalization";
import { pickFont } from "./files";

const EFFECT_NAMES: Record<WindowEffect, string> = { mica: "Mica", acrylic: "Acrílico", none: "Nenhum" };

function useS() {
  return [useSettings((x) => x.settings), useSettings((x) => x.update)] as const;
}

export function GeneralPage() {
  const [s, update] = useS();
  const launch = useConnection((x) => x.launch);
  const applied = launch?.effect ?? "none";
  const effectNote =
    s.effect === "none"
      ? "Fundo sólido, como no WhatsApp."
      : applied === s.effect
        ? `${EFFECT_NAMES[applied]} aplicado na barra de título e no trilho.`
        : launch
          ? `Reinicie o EmberZap para aplicar. Em uso agora: ${EFFECT_NAMES[applied]}.`
          : "Aplicado pelo aplicativo da área de trabalho.";
  return (
    <div className="pb-6">
      <Group title="Iniciar e fechar">
        <ToggleRow title="Iniciar com o Windows" description="Abre o EmberZap quando você entra no Windows." checked={s.launchAtStartup} onChange={(launchAtStartup) => void update({ launchAtStartup })} />
        <ToggleRow title="Iniciar minimizado" description="Ao abrir com o Windows, começa só na bandeja." checked={s.startMinimized} onChange={(startMinimized) => void update({ startMinimized })} />
        <ToggleRow title="Fechar para a bandeja" description="O X esconde a janela e o EmberZap continua recebendo mensagens." checked={s.closeToTray} onChange={(closeToTray) => void update({ closeToTray })} />
      </Group>
      <Divider />
      <Group title="Janela">
        <StackRow title="Efeito da janela" description={effectNote}>
          <Segmented<WindowEffect>
            label="Efeito da janela"
            value={s.effect}
            onChange={(effect) => void update({ effect })}
            options={[
              { value: "none", label: "Nenhum" },
              { value: "mica", label: "Mica" },
              { value: "acrylic", label: "Acrílico" },
            ]}
          />
        </StackRow>
      </Group>
    </div>
  );
}

export function AccountPage() {
  const [s, update] = useS();
  const account = useConnection((x) => x.account);
  const launch = useConnection((x) => x.launch);
  return (
    <div className="pb-6">
      <Group title="Segurança">
        <ToggleRow
          title="Notificações de segurança"
          description="Avisa na conversa quando o código de segurança de um contato muda (ex.: ele reinstalou o WhatsApp)."
          checked={s.securityNotifications}
          onChange={(securityNotifications) => void update({ securityNotifications })}
        />
        <Note icon={IconLock}>As mensagens e ligações pessoais são protegidas com a criptografia de ponta a ponta.</Note>
      </Group>
      <Divider />
      <Group title="Dados da conta">
        <InfoRow label="Número" value={account ? (phoneFromJid(account.jid) ?? account.jid) : "—"} selectable />
        <InfoRow label="Nome no WhatsApp" value={account?.pushName || "—"} />
        <InfoRow label="Este aparelho" value={`EmberZap${launch ? ` ${launch.version}` : ""} · aparelho conectado`} />
      </Group>
      <Divider />
      <div className="pt-2">
        <NavRow icon={IconLogout} title="Sair" subtitle="Desconecta este computador da sua conta" danger onClick={() => useUi.getState().setLogoutOpen(true)} />
      </div>
    </div>
  );
}

export function ChatsPage() {
  const [s, update] = useS();
  return (
    <div className="pb-6">
      <Group title="Aparência">
        <StackRow title="Tema" description="“Sistema” acompanha o modo claro/escuro do Windows.">
          <Segmented<ThemeMode>
            label="Tema"
            value={s.theme}
            onChange={(theme) => void update({ theme })}
            options={[
              { value: "system", label: "Sistema", icon: IconThemeSystem },
              { value: "dark", label: "Escuro", icon: IconThemeDark },
              { value: "light", label: "Claro", icon: IconThemeLight },
            ]}
          />
        </StackRow>
        <NavRow icon={IconWallpaper} title="Papel de parede" subtitle="Fundo das conversas, um para cada tema" onClick={() => useUi.getState().setWallpaperDefaultOpen(true)} />
      </Group>
      <Divider />
      <Group title="Configurações de conversas">
        <ToggleRow
          title="Enter envia a mensagem"
          description={s.enterToSend ? "Shift+Enter quebra a linha." : "Ctrl+Enter envia; Enter quebra a linha."}
          checked={s.enterToSend}
          onChange={(enterToSend) => void update({ enterToSend })}
        />
      </Group>
      <Divider />
      <EmojiFontSettings />
      <Divider />
      <div className="px-6">
        <AppIconSettings />
      </div>
    </div>
  );
}

/** Fonte de emoji: a embutida (Noto) ou um arquivo do usuário; vale ao recarregar a janela. */
function EmojiFontSettings() {
  const [s, update] = useS();
  const [busy, setBusy] = useState(false);
  const custom = !!s.customEmojiFontPath;
  const fileName = s.customEmojiFontPath?.split(/[\\/]/).pop() ?? null;
  const applyNow = () => window.location.reload();

  const choose = async () => {
    try {
      const source = await pickFont("Escolher fonte de emoji");
      if (!source) return;
      setBusy(true);
      const imported = await api.importEmojiFont(source);
      await update({ customEmojiFontPath: imported.path, customEmojiFontUrl: imported.url });
      applyNow();
    } catch (e) {
      reportError("Fonte de emoji", e);
    } finally {
      setBusy(false);
    }
  };

  const reset = async () => {
    await update({ customEmojiFontPath: null, customEmojiFontUrl: null });
    applyNow();
  };

  return (
    <Group title="Emojis">
      <StackRow
        title="Fonte de emoji"
        description={
          custom
            ? `Usando a fonte escolhida por você (${fileName}).`
            : "Usando a embutida (Noto Color Emoji). Você pode escolher um arquivo de fonte de emoji (.ttf, .otf, .woff2) que tenha no computador."
        }
      >
        <div className="flex flex-wrap items-center gap-2">
          <span className="text-[26px] leading-none" aria-hidden>
            😀😂😍🙏❤️🇧🇷
          </span>
          <Button size="sm" variant="secondary" loading={busy} onClick={() => void choose()}>
            {custom ? "Trocar arquivo…" : "Escolher arquivo…"}
          </Button>
          {custom && (
            <Button size="sm" variant="ghost" onClick={() => void reset()}>
              Usar a padrão
            </Button>
          )}
        </div>
      </StackRow>
    </Group>
  );
}

/** Fundo padrão das conversas (Configurações › Conversas › Papel de parede). Montado pelo App. */
export function DefaultWallpaperDialog() {
  const open = useUi((s) => s.wallpaperDefaultOpen);
  const close = () => useUi.getState().setWallpaperDefaultOpen(false);
  return (
    <Modal open={open} onClose={close} icon={IconWallpaper} title="Papel de parede" description="Fundo de todas as conversas. Para uma conversa só, use “Papel de parede…” no menu ⋮ dela." width={660}>
      <ChatBackgroundSettings />
    </Modal>
  );
}

function DeviceSelect({ label, value, devices, onChange }: { label: string; value: string | null; devices: AudioDevices["inputs"]; onChange: (id: string | null) => void }) {
  const known = value == null || devices.some((d) => d.id === value);
  return (
    <select
      aria-label={label}
      value={value ?? ""}
      onChange={(e) => onChange(e.target.value || null)}
      className="h-10 w-full rounded-lg border border-chip-border bg-surface px-3 text-[14px] text-fg outline-none focus-visible:border-accent"
    >
      <option value="">Padrão do Windows</option>
      {!known && <option value={value!}>Dispositivo desconectado</option>}
      {devices.map((d) => (
        <option key={d.id} value={d.id}>
          {d.name}
          {d.isDefault ? " (padrão)" : ""}
        </option>
      ))}
    </select>
  );
}

export function VideoVoicePage() {
  const [s, update] = useS();
  const [devices, setDevices] = useState<AudioDevices | null>(null);
  const [testing, setTesting] = useState(false);
  const load = () =>
    api
      .listAudioDevices()
      .then(setDevices)
      .catch((e) => {
        setDevices({ inputs: [], outputs: [] });
        reportError("audio_devices", e);
      });
  useEffect(() => {
    void load();
  }, []);

  const test = async () => {
    setTesting(true);
    try {
      await api.testAudioOutput();
    } catch (e) {
      reportError("audio_devices", e);
    } finally {
      setTimeout(() => setTesting(false), 600);
    }
  };

  return (
    <div className="pb-6">
      {!devices ? (
        <div className="flex justify-center pt-10">
          <Spinner size={20} className="text-accent" />
        </div>
      ) : (
        <>
          <Group title="Microfone">
            <StackRow title="Entrada" description="Usado para gravar mensagens de voz.">
              <DeviceSelect label="Microfone" value={s.inputDevice} devices={devices.inputs} onChange={(inputDevice) => void update({ inputDevice })} />
            </StackRow>
          </Group>
          <Group title="Alto-falantes">
            <StackRow title="Saída" description="Onde tocam as mensagens de voz e os sons.">
              <DeviceSelect label="Alto-falantes" value={s.outputDevice} devices={devices.outputs} onChange={(outputDevice) => void update({ outputDevice })} />
              <div className="mt-2.5 flex gap-2">
                <Button size="sm" variant="secondary" icon={IconVoiceNote} loading={testing} onClick={() => void test()}>
                  Testar som
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void load()}>
                  Atualizar lista
                </Button>
              </div>
            </StackRow>
          </Group>
        </>
      )}
      <Divider />
      <Note icon={IconCall}>Chamadas de vídeo não são suportadas. Ligações de voz 1:1 são experimentais; para o resto, use o celular.</Note>
    </div>
  );
}

export function NotificationsPage() {
  const [s, update] = useS();
  const off = !s.notifications;
  return (
    <div className="pb-6">
      <Group title="Mensagens">
        <ToggleRow title="Notificações de mensagens" description="Avisa no Windows quando chega mensagem com a janela fora de foco." checked={s.notifications} onChange={(notifications) => void update({ notifications })} />
        <ToggleRow title="Mostrar prévia" description="Exibe o texto da mensagem na notificação." disabled={off} checked={s.notificationPreview} onChange={(notificationPreview) => void update({ notificationPreview })} />
        <ToggleRow title="Sons" description="Toca um som ao receber mensagem." disabled={off} checked={s.messageSound} onChange={(messageSound) => void update({ messageSound })} />
        <ToggleRow title="Reações" description="Avisa quando reagem às suas mensagens." disabled={off} checked={s.reactionNotifications} onChange={(reactionNotifications) => void update({ reactionNotifications })} />
      </Group>
      <Divider />
      <Group title="Grupos">
        <ToggleRow title="Notificações de grupos" disabled={off} checked={s.groupNotifications} onChange={(groupNotifications) => void update({ groupNotifications })} />
        <ToggleRow title="Sons de grupos" disabled={off || !s.groupNotifications} checked={s.groupSound} onChange={(groupSound) => void update({ groupSound })} />
      </Group>
      <Note icon={IconInfo}>Conversas silenciadas não notificam. Para silenciar uma, clique nela com o botão direito.</Note>
    </div>
  );
}

export const SHORTCUTS: { keys: string; what: string }[] = [
  { keys: "Ctrl+1 … Ctrl+5", what: "Conversas, Ligações, Status, Canais, Comunidades" },
  { keys: "Ctrl+N", what: "Nova conversa" },
  { keys: "Ctrl+F", what: "Pesquisar conversas (na conversa aberta: pesquisar nela)" },
  { keys: "Ctrl+,", what: "Configurações" },
  { keys: "↑ / ↓", what: "Andar pela lista de conversas" },
  { keys: "Enter", what: "Abrir a conversa selecionada" },
  { keys: "Shift+F10", what: "Menu da conversa selecionada" },
  { keys: "Esc", what: "Limpar a busca / voltar / fechar" },
  { keys: "Enter", what: "Enviar mensagem (Shift+Enter quebra a linha)" },
  { keys: "Ctrl+Enter", what: "Enviar com “Enter envia” desligado" },
];

export function ShortcutsPage() {
  return (
    <div className="px-6 pt-2 pb-6">
      <div className="divide-y divide-divider">
        {SHORTCUTS.map((s, i) => (
          <div key={i} className="flex items-start gap-4 py-3">
            <span className="min-w-0 flex-1 text-[14.5px] leading-snug text-fg">{s.what}</span>
            <kbd className="shrink-0 rounded-md border border-chip-border bg-surface px-2 py-0.5 font-sans text-[12.5px] whitespace-nowrap text-fg">{s.keys}</kbd>
          </div>
        ))}
      </div>
    </div>
  );
}

const CREDITS: { name: string; what: string; license: string }[] = [
  { name: "whatsapp-rust", what: "protocolo do WhatsApp em Rust", license: "MIT" },
  { name: "Tauri", what: "janela e ponte com o sistema", license: "MIT / Apache-2.0" },
  { name: "React", what: "interface", license: "MIT" },
  { name: "Lucide", what: "ícones", license: "ISC" },
  { name: "Tailwind CSS", what: "estilos", license: "MIT" },
  { name: "Motion", what: "animações", license: "MIT" },
  { name: "TanStack Virtual", what: "listas longas", license: "MIT" },
];

export function HelpPage() {
  const launch = useConnection((x) => x.launch);
  return (
    <div className="pb-6">
      <Group title="Sobre">
        <InfoRow label="Versão" value={`${launch?.version ?? "—"}${launch?.demo ? " (demonstração)" : ""}`} selectable />
        <Note icon={IconWarning}>
          O EmberZap é um cliente <strong className="font-semibold text-fg">não oficial</strong> do WhatsApp, sem vínculo com o WhatsApp LLC ou a Meta. Usar clientes
          não oficiais pode violar os termos de serviço do WhatsApp.
        </Note>
        <Note icon={IconLock}>O histórico fica guardado só neste computador.</Note>
      </Group>
      <Divider />
      <Group title="Relatar um problema">
        <Note icon={IconInfo}>
          O registro de funcionamento (log) ajuda a descobrir o que deu errado. Ele não guarda o texto das mensagens e mostra só os 4 últimos dígitos dos números.
        </Note>
        <div className="px-6 py-2">
          <Button size="sm" variant="secondary" icon={IconFolder} onClick={() => api.openLogsFolder().catch((e) => reportError("Abrir a pasta de logs", e))}>
            Abrir pasta de logs
          </Button>
        </div>
      </Group>
      <Divider />
      <Group title="Créditos e licenças">
        {CREDITS.map((c) => (
          <div key={c.name} className="flex items-baseline gap-3 px-6 py-1.5 text-[14px]">
            <span className="text-fg">{c.name}</span>
            <span className="min-w-0 flex-1 truncate text-muted">{c.what}</span>
            <span className="shrink-0 text-[12.5px] text-muted">{c.license}</span>
          </div>
        ))}
        <Note icon={IconExternal}>O código do EmberZap e a lista completa de licenças acompanham o programa (LICENSE).</Note>
      </Group>
    </div>
  );
}
