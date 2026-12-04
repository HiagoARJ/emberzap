import { createContext, Fragment, memo, useContext, useMemo, type ReactNode } from "react";
import { toast } from "sonner";
import { errorMessage } from "@/lib/ipc";
import type { Mention } from "@/lib/types";
import { useUi } from "@/stores/ui";
import { backend } from "./backend";
import { parseMessage, type Block, type Span } from "./format";

export function openUrl(url: string) {
  backend.api.openUrl(url).catch((e) => toast.error("Não deu para abrir o link", { description: errorMessage(e) }));
}

/** O backend entrega cada menção como `@⁨Nome⁩` (isolamentos U+2068/U+2069, invisíveis). */
const MENTION = /@⁨([^⁩]*)⁩/g;

/** Menções da mensagem: dão a conversa de cada `@nome` para o clique. */
const MentionsContext = createContext<readonly Mention[] | undefined>(undefined);

/** Texto com as menções destacadas (verde e negrito, como no WhatsApp); com conversa conhecida,
 *  clicar abre a conversa da pessoa. */
function withMentions(text: string, mentions: readonly Mention[] | undefined): ReactNode {
  if (!text.includes("⁨")) return text;
  const out: ReactNode[] = [];
  let last = 0;
  for (const m of text.matchAll(MENTION)) {
    const at = m.index ?? 0;
    if (at > last) out.push(text.slice(last, at));
    const jid = mentions?.find((x) => x.name === m[1])?.jid;
    out.push(
      jid ? (
        <span
          key={at}
          role="link"
          className="wa-mention wa-mention-link"
          onClick={(e) => {
            e.preventDefault();
            e.stopPropagation();
            useUi.getState().openChat(jid);
          }}
        >
          @{m[1]}
        </span>
      ) : (
        <span key={at} className="wa-mention">
          @{m[1]}
        </span>
      ),
    );
    last = at + m[0].length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

function SpanView({ span }: { span: Span }) {
  const { bold, italic, strike, mono } = span.style;
  const mentions = useContext(MentionsContext);
  let node: ReactNode = withMentions(span.text, mentions);
  if (mono) node = <code className="wa-mono">{node}</code>;
  if (strike) node = <s>{node}</s>;
  if (italic) node = <em>{node}</em>;
  if (bold) node = <strong>{node}</strong>;
  if (span.link) {
    const url = span.link;
    node = (
      <a
        href={url}
        className="wa-link"
        title={url}
        onClick={(e) => {
          e.preventDefault();
          e.stopPropagation();
          openUrl(url);
        }}
      >
        {node}
      </a>
    );
  }
  return <>{node}</>;
}

function Line({ spans }: { spans: Span[] }) {
  return (
    <>
      {spans.map((s, i) => (
        <SpanView key={i} span={s} />
      ))}
    </>
  );
}

function Lines({ lines, tail }: { lines: Span[][]; tail?: ReactNode }) {
  return (
    <>
      {lines.map((l, i) => (
        <Fragment key={i}>
          {i > 0 && <br />}
          <Line spans={l} />
        </Fragment>
      ))}
      {tail}
    </>
  );
}

function BlockView({ block, tail }: { block: Block; tail?: ReactNode }) {
  switch (block.type) {
    case "para":
      return (
        <span className="wa-para">
          <Lines lines={block.lines} tail={tail} />
        </span>
      );
    case "quote":
      return (
        <span className="wa-quote">
          <Lines lines={block.lines} />
        </span>
      );
    case "pre":
      return <code className="wa-pre">{block.text}</code>;
    case "list":
      return (
        <span className="wa-list">
          {block.items.map((item, i) => (
            <span key={i} className="wa-li">
              <span className="wa-li-mark" aria-hidden>
                {item.marker}
              </span>
              <span className="min-w-0">
                <Line spans={item.spans} />
              </span>
            </span>
          ))}
        </span>
      );
  }
}

/**
 * Texto de mensagem com a formatação do WhatsApp. `tail` vai no fim do último parágrafo — é o
 * espaço reservado para hora e tiques, que flutuam no canto da bolha.
 */
/** Blocos já analisados por texto. A lista virtualizada desmonta e remonta bolhas ao rolar; com o
 *  cache, voltar a uma mensagem não refaz a análise. Os blocos são só lidos, nunca alterados. */
const PARSE_CACHE_MAX = 4000;
const parsed = new Map<string, Block[]>();

function parseCached(text: string): Block[] {
  let blocks = parsed.get(text);
  if (blocks) return blocks;
  blocks = parseMessage(text);
  if (parsed.size >= PARSE_CACHE_MAX) parsed.delete(parsed.keys().next().value!);
  parsed.set(text, blocks);
  return blocks;
}

export const RichText = memo(function RichText({
  text,
  tail,
  className,
  mentions,
}: {
  text: string;
  tail?: ReactNode;
  className?: string;
  mentions?: readonly Mention[];
}) {
  const blocks = useMemo(() => parseCached(text), [text]);
  const last = blocks[blocks.length - 1];
  return (
    <MentionsContext.Provider value={mentions}>
      <span className={className ? `wa-text ${className}` : "wa-text"}>
        {blocks.map((b, i) => (
          <BlockView key={i} block={b} tail={i === blocks.length - 1 && b.type === "para" ? tail : undefined} />
        ))}
        {last && last.type !== "para" && tail && <span className="wa-para">{tail}</span>}
      </span>
    </MentionsContext.Provider>
  );
});
