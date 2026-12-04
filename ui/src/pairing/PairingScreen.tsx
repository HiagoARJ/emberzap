/**
 * Tela de pareamento: QR code (padrão) ou código por número de telefone.
 * Aparece enquanto o estado é starting/waitingForQr/pairingCode/loggedOut e não há conversas.
 */
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { toast } from "sonner";
import { Button } from "@/components/Button";
import { Logo } from "@/components/Logo";
import { Spinner } from "@/components/Spinner";
import { viewSwap } from "@/components/motion";
import { IconCall, IconCopy, IconLock, IconMenu, IconSettings } from "@/icons";
import { cn } from "@/lib/cn";
import { formatCountdown, formatPairingCode, formatPhoneInput, phoneDigits } from "@/lib/format";
import { api, errorMessage } from "@/lib/ipc";
import { useConnection } from "@/stores/connection";
import { QrCode } from "./QrCode";
import { useCountdown } from "./useCountdown";

type Mode = "qr" | "phone";

function Steps({ children }: { children: ReactNode[] }) {
  return (
    <ol className="mt-6 flex flex-col gap-4">
      {children.map((c, i) => (
        <li key={i} className="flex items-start gap-3.5 text-[15px] leading-relaxed text-fg/90">
          <span className="mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-full border border-muted/50 text-xs font-medium text-muted">
            {i + 1}
          </span>
          <span className="min-w-0">{c}</span>
        </li>
      ))}
    </ol>
  );
}

const B = ({ children }: { children: ReactNode }) => <strong className="font-semibold text-fg">{children}</strong>;

const Inline = ({ icon: Icon }: { icon: typeof IconMenu }) => (
  <span className="mx-0.5 inline-flex h-5 w-5 translate-y-[3px] items-center justify-center rounded bg-surface text-muted">
    <Icon size={13} />
  </span>
);

function Countdown({ secs, total }: { secs: number | null; total: number }) {
  if (secs == null) return null;
  const pct = Math.max(0, Math.min(1, secs / total));
  return (
    <div className="mt-4 flex w-full flex-col items-center gap-2">
      <div className="h-1 w-40 overflow-hidden rounded-full bg-surface">
        <div className="h-full rounded-full bg-accent transition-[width] duration-300 ease-linear" style={{ width: `${pct * 100}%` }} />
      </div>
      <span className="text-xs text-muted tabular-nums" aria-live="off">
        {secs > 0 ? `O código expira em ${formatCountdown(secs)}` : "Atualizando o código…"}
      </span>
    </div>
  );
}

function QrPanel() {
  const state = useConnection((s) => s.state);
  const deadline = useConnection((s) => s.codeDeadline);
  const secs = useCountdown(state.state === "waitingForQr" ? deadline : null);
  const [total, setTotal] = useState(60);
  const code = state.state === "waitingForQr" ? state.code : null;

  useEffect(() => {
    if (state.state === "waitingForQr") setTotal(state.expiresInSecs || 60);
  }, [state]);

  const expired = secs !== null && secs <= 0;
  return (
    <div className="flex flex-col items-center">
      <div className="relative flex h-[288px] w-[288px] items-center justify-center overflow-hidden rounded-2xl bg-white p-3 shadow-[0_10px_40px_-18px_rgb(0_0_0/0.6)]">
        <AnimatePresence mode="wait" initial={false}>
          {code ? (
            <motion.div key={code} initial={{ opacity: 0, scale: 0.98 }} animate={{ opacity: expired ? 0.15 : 1, scale: 1 }} exit={{ opacity: 0 }} transition={viewSwap}>
              <QrCode value={code} size={264} />
            </motion.div>
          ) : (
            <motion.div key="wait" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} className="flex flex-col items-center gap-3 text-[#54656f]">
              <Spinner size={28} className="text-[#00a884]" />
              <span className="text-sm">Gerando QR code…</span>
            </motion.div>
          )}
        </AnimatePresence>
        {code && (
          <span className="pointer-events-none absolute inset-0 m-auto flex h-12 w-12 items-center justify-center rounded-xl bg-white shadow-sm">
            <Logo size={34} />
          </span>
        )}
      </div>
      <Countdown secs={secs} total={total} />
    </div>
  );
}

function CodeBoxes({ code }: { code: string }) {
  const chars = formatPairingCode(code).split("");
  return (
    <div className="selectable flex items-center gap-1.5 font-mono" aria-label={`Código ${formatPairingCode(code)}`}>
      {chars.map((ch, i) =>
        ch === "-" ? (
          <span key={i} className="w-3 text-center text-2xl text-muted" aria-hidden>
            –
          </span>
        ) : (
          <span key={i} className="flex h-14 w-11 items-center justify-center rounded-lg border border-divider bg-surface text-[26px] font-semibold text-fg" aria-hidden>
            {ch}
          </span>
        ),
      )}
    </div>
  );
}

function PhonePanel({ onBack }: { onBack: () => void }) {
  const state = useConnection((s) => s.state);
  const deadline = useConnection((s) => s.codeDeadline);
  const secs = useCountdown(state.state === "pairingCode" ? deadline : null);
  const [phone, setPhone] = useState("+55 ");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [editing, setEditing] = useState(state.state !== "pairingCode");
  const input = useRef<HTMLInputElement>(null);
  const code = state.state === "pairingCode" && !editing ? state.code : null;

  useEffect(() => {
    if (state.state === "pairingCode") setEditing(false);
  }, [state]);

  useEffect(() => {
    if (editing) setTimeout(() => input.current?.focus(), 50);
  }, [editing]);

  const digits = phoneDigits(phone);
  const valid = digits.length >= 10 && digits.length <= 15;

  const submit = async () => {
    if (!valid || busy) return;
    setBusy(true);
    setError(null);
    try {
      await api.requestPairingCode(digits);
      setEditing(false);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = async () => {
    if (!code) return;
    try {
      await navigator.clipboard.writeText(formatPairingCode(code));
      toast.success("Código copiado");
    } catch {
      toast.error("Não foi possível copiar o código");
    }
  };

  if (code) {
    return (
      <div className="flex flex-col items-center">
        <div className="text-sm text-muted">Digite este código no celular</div>
        <div className="mt-4">
          <CodeBoxes code={code} />
        </div>
        <Button variant="secondary" size="sm" icon={IconCopy} className="mt-5" onClick={() => void copy()}>
          Copiar código
        </Button>
        <Countdown secs={secs} total={160} />
        <div className="mt-5 flex gap-4 text-sm">
          <Button variant="link" onClick={() => setEditing(true)}>
            Usar outro número
          </Button>
          <Button variant="link" onClick={onBack}>
            Conectar com QR code
          </Button>
        </div>
      </div>
    );
  }

  return (
    <form
      className="flex w-[300px] flex-col"
      onSubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <label htmlFor="pair-phone" className="text-sm text-muted">
        Número de telefone com código do país
      </label>
      <input
        id="pair-phone"
        ref={input}
        value={phone}
        inputMode="tel"
        autoComplete="tel"
        spellCheck={false}
        onChange={(e) => {
          setPhone(formatPhoneInput(e.target.value) || "+");
          setError(null);
        }}
        aria-invalid={!!error}
        aria-describedby={error ? "pair-phone-err" : undefined}
        className={cn(
          "mt-2 h-12 rounded-xl border bg-surface px-4 text-lg tracking-wide text-fg tabular-nums outline-none transition-colors",
          error ? "border-danger" : "border-divider focus:border-accent",
        )}
      />
      <div className="min-h-10 pt-2 text-[13px]">
        {error && (
          <span id="pair-phone-err" role="alert" className="text-danger">
            {error}
          </span>
        )}
      </div>
      <Button type="submit" variant="primary" size="lg" loading={busy} disabled={!valid}>
        Avançar
      </Button>
      <Button variant="link" className="mt-5 self-center text-sm" onClick={onBack}>
        Conectar com QR code
      </Button>
    </form>
  );
}

export function PairingScreen() {
  const state = useConnection((s) => s.state);
  const [mode, setMode] = useState<Mode>(state.state === "pairingCode" ? "phone" : "qr");

  useEffect(() => {
    if (state.state === "pairingCode") setMode("phone");
  }, [state.state]);

  const phone = mode === "phone";
  return (
    <div className="flex min-h-0 flex-1 overflow-y-auto rounded-t-xl border-t border-divider bg-app">
      <div className="m-auto flex w-full max-w-[920px] flex-col items-center px-6 py-8">
        <motion.div
          initial={{ opacity: 0, y: 12 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.35, ease: [0.16, 1, 0.3, 1] }}
          className="w-full rounded-3xl bg-panel px-12 py-11 shadow-[0_1px_0_0_var(--divider),0_20px_60px_-30px_rgb(0_0_0/0.5)]"
        >
          <div className="flex flex-wrap items-start justify-between gap-x-12 gap-y-8">
            <div className="min-w-[280px] flex-1">
              {state.state === "loggedOut" && (
                <div className="mb-5 rounded-xl bg-warn-soft px-4 py-2.5 text-sm text-fg">Você saiu da conta. Conecte de novo para continuar.</div>
              )}
              <h1 className="text-[28px] leading-tight font-light text-fg">
                {phone ? "Conectar com número de telefone" : "Use o EmberZap no seu computador"}
              </h1>
              <AnimatePresence mode="wait" initial={false}>
                <motion.div key={mode} initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.15 }}>
                  {phone ? (
                    <Steps>
                      {[
                        <>Abra o <B>WhatsApp</B> no seu celular.</>,
                        <>
                          Toque em <B>Mais opções</B> <Inline icon={IconMenu} /> no Android ou em <B>Configurações</B> <Inline icon={IconSettings} /> no iPhone.
                        </>,
                        <>
                          Toque em <B>Dispositivos conectados</B> › <B>Conectar dispositivo</B>.
                        </>,
                        <>
                          Toque em <B>Conectar com número de telefone</B> e digite o código mostrado aqui.
                        </>,
                      ]}
                    </Steps>
                  ) : (
                    <Steps>
                      {[
                        <>Abra o <B>WhatsApp</B> no seu celular.</>,
                        <>
                          Toque em <B>Mais opções</B> <Inline icon={IconMenu} /> no Android ou em <B>Configurações</B> <Inline icon={IconSettings} /> no iPhone.
                        </>,
                        <>
                          Toque em <B>Dispositivos conectados</B> › <B>Conectar dispositivo</B>.
                        </>,
                        <>Aponte o celular para esta tela para escanear o QR code.</>,
                      ]}
                    </Steps>
                  )}
                </motion.div>
              </AnimatePresence>
              {!phone && (
                <Button variant="link" icon={IconCall} className="mt-8 text-[15px]" onClick={() => setMode("phone")}>
                  Conectar com número de telefone
                </Button>
              )}
            </div>
            <div className="flex min-h-[288px] shrink-0 items-center justify-center">
              <AnimatePresence mode="wait" initial={false}>
                <motion.div key={mode} initial={{ opacity: 0, x: 12 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0, x: -12 }} transition={viewSwap}>
                  {phone ? <PhonePanel onBack={() => setMode("qr")} /> : <QrPanel />}
                </motion.div>
              </AnimatePresence>
            </div>
          </div>
        </motion.div>
        <p className="mt-6 flex max-w-[620px] items-start gap-2 text-center text-xs leading-relaxed text-muted">
          <IconLock size={14} className="mt-px shrink-0" />
          <span>
            O EmberZap é um cliente <strong className="font-semibold">não oficial</strong>, sem vínculo com o WhatsApp ou a Meta. Ele se conecta como um
            dispositivo vinculado à sua conta; as mensagens continuam protegidas com criptografia de ponta a ponta.
          </span>
        </p>
      </div>
    </div>
  );
}
