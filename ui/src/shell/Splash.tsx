import { Logo } from "@/components/Logo";
import { Spinner } from "@/components/Spinner";
import { IconLock } from "@/icons";

/** Abertura enquanto o primeiro estado do backend não chega (normalmente uma fração de segundo). */
export function Splash() {
  return (
    <div className="relative flex flex-1 flex-col items-center justify-center gap-5" role="status" aria-label="Carregando o EmberZap">
      <Logo size={64} />
      <div className="text-lg font-medium tracking-[0.2px] text-fg">EmberZap</div>
      <Spinner size={20} className="text-accent" />
      <div className="absolute bottom-8 flex items-center gap-1.5 text-xs text-muted">
        <IconLock size={12} />
        Criptografia de ponta a ponta
      </div>
    </div>
  );
}
