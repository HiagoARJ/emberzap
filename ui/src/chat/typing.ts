// "digitando…" enviado pelo compositor — porte de `Composer::on_user_input` do egui.

/** Parado por esse tempo, o "digitando…" é desligado. */
export const TYPING_IDLE_MS = 5_000;
/** O WhatsApp expira o "digitando…" sozinho; reenviamos enquanto a pessoa continua escrevendo. */
export const TYPING_REFRESH_MS = 10_000;

export class TypingNotifier {
  private sentAt: number | null = null;
  private idle: ReturnType<typeof setTimeout> | null = null;

  constructor(private readonly send: (typing: boolean) => void) {}

  get active(): boolean {
    return this.sentAt !== null;
  }

  /** A cada mudança no campo. `hasText` = o campo tem algo além de espaços. */
  input(hasText: boolean): void {
    if (!hasText) {
      this.stop();
      return;
    }
    const now = Date.now();
    if (this.sentAt === null || now - this.sentAt >= TYPING_REFRESH_MS) {
      this.sentAt = now;
      this.send(true);
    }
    if (this.idle) clearTimeout(this.idle);
    this.idle = setTimeout(() => this.stop(), TYPING_IDLE_MS);
  }

  /** Ao enviar, trocar de conversa ou parar de digitar. */
  stop(): void {
    if (this.idle) clearTimeout(this.idle);
    this.idle = null;
    if (this.sentAt !== null) {
      this.sentAt = null;
      this.send(false);
    }
  }
}
