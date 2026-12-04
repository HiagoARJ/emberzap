// Linha do tempo virtualizada. A âncora no fim (`anchorTo: "end"`) do virtual-core faz o
// trabalho de chat: mantém a posição quando páginas antigas entram em cima, segue o fim quando
// chega mensagem com a lista já no fim e compensa miniaturas que crescem ao carregar.
import { useVirtualizer } from "@tanstack/react-virtual";
import { AnimatePresence, motion } from "motion/react";
import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { IconScrollDown } from "@/icons";
import type { Message, MessageKey } from "@/lib/types";
import { useSettings } from "@/stores/settings";
import { albumHeight } from "./Album";
import { shouldAutoDownload } from "./autoDownload";
import { DayRow, MessageBubble, SystemRow } from "./Bubble";
import { buildRows, rowIndexOf, type Row } from "./rows";
import { loadOlder, requestVisibleDownloads, setAtEnd, useChatStore } from "./store";
import { Spinner } from "@/components";

/** Distância do topo (px) que dispara a página anterior. */
const LOAD_OLDER_MARGIN = 900;
/** Até aqui do fim conta como "no fim". */
const END_THRESHOLD = 48;

/** Linha de texto da bolha (`line-height` do `.fz-bubble`). */
const LINE_PX = 19;
/** Largura média de um caractere a 14,2 px, para estimar quantos cabem por linha. */
const CHAR_PX = 7.2;

/** Linhas que um texto ocupa com `perLine` caracteres por linha (cada parágrafo, ao menos 1). */
function textLines(text: string, perLine: number): number {
  let lines = 0;
  for (const part of text.split("\n")) lines += Math.max(1, Math.ceil(part.length / perLine));
  return lines;
}

/**
 * Altura provável de uma linha antes de ela ser medida. Quanto mais perto da real, menor a
 * correção quando ela entra na tela: posts longos de canal (20+ linhas e cartão de link)
 * estimados como uma linha só faziam a conversa pular ao rolar para cima.
 */
function estimate(row: Row | undefined, messages: Message[], perLine: number): number {
  if (!row) return 60;
  if (row.type === "day") return 48;
  const extra = row.firstOfRun ? 12 : 2;
  if (row.album) return albumHeight(row.album.length) + 8 + extra;
  const m = messages[row.index];
  if (!m) return 40 + extra;
  const quote = m.quoted ? 62 : 0;
  const c = m.content;
  const caption = (text: string | null | undefined) => (text?.trim() ? textLines(text, perLine) * LINE_PX + 12 : 0);
  switch (c.type) {
    case "text": {
      const card = m.linkPreview ? (m.linkPreview.large ? 330 : 90) : 0;
      return textLines(c.text, perLine) * LINE_PX + 26 + card + quote + extra;
    }
    case "media":
      switch (c.media.kind) {
        case "image":
        case "video":
        case "gif":
          return 260 + caption(c.media.caption) + quote + extra;
        case "sticker":
          return 216 + extra;
        case "document":
          return 110 + caption(c.media.caption) + quote + extra;
        default:
          return 70 + quote + extra;
      }
    case "location":
      return 250 + extra;
    case "contactCard":
      return 110 + extra;
    case "system":
      return 40;
    default:
      return 40 + extra;
  }
}

/** Ajusta a rolagem quando a linha que mudou está acima do que se vê (soma os ajustes do quadro). */
function adjustAbove(item: { start: number }, _delta: number, instance: { scrollOffset: number | null }): boolean {
  const pending = (instance as unknown as { scrollAdjustments?: number }).scrollAdjustments ?? 0;
  return item.start < (instance.scrollOffset ?? 0) + pending;
}

function useToday(): Date {
  const [today, setToday] = useState(() => new Date());
  useEffect(() => {
    const now = new Date();
    const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 0, 0, 5).getTime() - now.getTime();
    const t = setTimeout(() => setToday(new Date()), midnight);
    return () => clearTimeout(t);
  }, [today]);
  return today;
}

export function Timeline() {
  const messages = useChatStore((s) => s.messages);
  const jid = useChatStore((s) => s.jid);
  const chat = useChatStore((s) => s.chat);
  const ownJid = useChatStore((s) => s.ownJid);
  const hasMore = useChatStore((s) => s.hasMore);
  const loadingOlder = useChatStore((s) => s.loadingOlder);
  const loading = useChatStore((s) => s.loading);
  const loadError = useChatStore((s) => s.loadError);
  const jump = useChatStore((s) => s.jump);
  const toEnd = useChatStore((s) => s.toEnd);
  const unseen = useChatStore((s) => s.unseen);
  const atEnd = useChatStore((s) => s.atEnd);
  const today = useToday();
  const group = chat?.kind === "group";

  const rows = useMemo(() => buildRows(messages, today), [messages, today]);

  const scroller = useRef<HTMLDivElement | null>(null);
  const [scrollEl, setScrollEl] = useState<HTMLDivElement | null>(null);
  // Caracteres por linha de uma bolha (65% da largura da área, menos o respiro): base das
  // estimativas de altura. Arredondado em degraus para não refazer tudo a cada pixel.
  const [perLine, setPerLine] = useState(60);
  useEffect(() => {
    const el = scrollEl;
    if (!el) return;
    const update = () => setPerLine(Math.max(20, Math.round((el.clientWidth * 0.65 - 40) / CHAR_PX / 5) * 5));
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [scrollEl]);
  // Funções estáveis entre quadros: o virtualizador refaz as medidas de TODAS as linhas quando
  // `getItemKey`/`estimateSize` mudam de identidade — com funções novas a cada render, cada
  // quadro de rolagem custava O(n) (milhares de linhas). Só mudam quando a lista muda.
  // Estimativas pré-calculadas: o virtualizador as consulta para milhares de linhas a cada
  // remedição, e um acesso a array é mais barato que refazer a conta.
  const estimates = useMemo(() => Float64Array.from(rows, (r) => estimate(r, messages, perLine)), [rows, messages, perLine]);
  const estimateSize = useCallback((i: number) => estimates[i] ?? 60, [estimates]);
  const getItemKey = useCallback((i: number) => rows[i]?.key ?? i, [rows]);
  const getScrollElement = useCallback(() => scroller.current, []);
  const v = useVirtualizer({
    count: rows.length,
    getScrollElement,
    estimateSize,
    getItemKey,
    overscan: 10,
    paddingStart: 8,
    paddingEnd: 14,
    anchorTo: "end",
    followOnAppend: true,
    scrollEndThreshold: END_THRESHOLD,
  });
  // Linha acima da tela que muda de altura ao ser medida: compensa sempre a rolagem. O padrão
  // da biblioteca não compensa rolando para cima (para não brigar com o gesto), mas num chat é
  // justamente rolando para cima que as linhas antigas entram, e tudo embaixo pulava.
  v.shouldAdjustScrollPositionOnItemSizeChange = adjustAbove;

  // Mensagens que chegaram com a conversa aberta ganham a animação de entrada; o histórico não.
  // Só roda quando a lista muda — rolar redesenha a linha do tempo a cada quadro e percorrer
  // milhares de mensagens ali seria trabalho jogado fora.
  const known = useRef<Set<string> | null>(null);
  const fresh = useRef(new Set<string>());
  const seenList = useRef<typeof messages | null>(null);
  if (known.current === null && messages.length) known.current = new Set(messages.map((m) => m.key.id));
  if (known.current && seenList.current !== messages) {
    seenList.current = messages;
    for (let i = messages.length - 1; i >= Math.max(0, messages.length - 20); i--) {
      const id = messages[i]!.key.id;
      if (known.current.has(id)) break;
      known.current.add(id);
      fresh.current.add(id);
      // Rolar para longe e voltar remonta a linha; a animação não deve repetir.
      setTimeout(() => fresh.current.delete(id), 800);
    }
    for (const m of messages) known.current.add(m.key.id);
  }

  // Primeira página: começa no fim. Até as medidas assentarem, o botão "ir para o fim" não
  // aparece — senão pisca na abertura.
  const opened = useRef(false);
  const [settled, setSettled] = useState(false);
  useLayoutEffect(() => {
    if (opened.current || !rows.length) return;
    opened.current = true;
    v.scrollToIndex(rows.length - 1, { align: "end" });
    setTimeout(() => setSettled(true), 400);
  }, [rows.length, v]);

  // A área encolheu (barra de resposta, busca, campo com várias linhas): quem estava no fim
  // continua no fim. A âncora do virtualizador cobre itens que mudam, não a janela.
  // "Estava no fim" vem do estado do virtualizador (`atEndRef`, do último render), não de ler
  // `scrollHeight` a cada evento de rolagem — isso força layout síncrono em todo quadro.
  const atEndRef = useRef(true);
  useEffect(() => {
    const el = scrollEl;
    if (!el) return;
    let height = el.clientHeight;
    const ro = new ResizeObserver(() => {
      if (el.clientHeight === height) return;
      height = el.clientHeight;
      if (atEndRef.current) el.scrollTop = el.scrollHeight;
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [scrollEl]);

  // Depois de enviar: vai para o fim mesmo que estivesse lendo lá em cima.
  const lastToEnd = useRef(toEnd);
  useEffect(() => {
    if (toEnd === lastToEnd.current) return;
    lastToEnd.current = toEnd;
    v.scrollToEnd();
  }, [toEnd, v]);

  // Citação ou busca pediu uma mensagem. As linhas no caminho ainda não foram medidas (estão só
  // estimadas); repetir depois que elas entram corrige a posição final.
  const rowsRef = useRef(rows);
  rowsRef.current = rows;
  const messagesRef = useRef(messages);
  messagesRef.current = messages;
  useEffect(() => {
    if (!jump) return;
    const go = () => {
      const index = rowIndexOf(rowsRef.current, messagesRef.current, jump.id);
      if (index >= 0) v.scrollToIndex(index, { align: "center" });
    };
    go();
    const timers = [80, 220, 480].map((ms) => setTimeout(go, ms));
    return () => timers.forEach(clearTimeout);
    // Só reage a um pedido novo.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [jump?.n]);

  const items = v.getVirtualItems();
  const offset = v.scrollOffset ?? 0;
  const totalSize = v.getTotalSize();
  const viewport = v.scrollRect?.height ?? 0;
  const distanceFromEnd = totalSize - offset - viewport;
  const isAtEnd = !rows.length || distanceFromEnd <= END_THRESHOLD + 8;
  atEndRef.current = isAtEnd;

  useEffect(() => setAtEnd(isAtEnd), [isAtEnd]);

  // Linhas realmente na tela (sem a margem de pré-desenho do virtualizador).
  let firstVisible = -1;
  let lastVisible = -1;
  for (const it of items) {
    if (it.end <= offset || it.start >= offset + viewport) continue;
    if (firstVisible < 0) firstVisible = it.index;
    lastVisible = it.index;
  }
  useVisibleDownloads(rows, messages, firstVisible, lastVisible, jid);

  // Perto do topo (ou conversa curta demais para rolar): busca a página anterior. Só depois que
  // a abertura assentou no fim — antes disso o deslocamento ainda é 0 e a página entraria à toa,
  // com a âncora calculada sobre uma posição velha. Tudo pelo estado do virtualizador: ler
  // `scrollTop`/`scrollHeight` aqui, logo depois do commit, forçaria layout a cada quadro.
  const nearTop = offset < LOAD_OLDER_MARGIN || totalSize <= viewport + 4;
  useEffect(() => {
    if (!settled || !hasMore || loadingOlder || loading || !nearTop) return;
    void loadOlder();
  }, [settled, nearTop, offset, hasMore, loadingOlder, loading, rows.length]);

  // Data flutuante no topo enquanto rola.
  const [showFloat, setShowFloat] = useState(false);
  useEffect(() => {
    if (v.isScrolling) {
      setShowFloat(true);
      return;
    }
    const t = setTimeout(() => setShowFloat(false), 1100);
    return () => clearTimeout(t);
  }, [v.isScrolling]);
  const topItem = items.find((it) => it.end > offset + 12);
  const topRow = topItem ? rows[topItem.index] : undefined;
  const floatLabel = topRow ? (topRow.type === "day" ? topRow.label : topRow.day) : null;
  // Um separador de verdade já ocupa o topo: o flutuante ficaria por cima dele.
  const dayAtTop = items.some((it) => rows[it.index]?.type === "day" && it.start > offset - 8 && it.start < offset + 60);

  if (loading && !messages.length) {
    return (
      <div className="flex h-full items-center justify-center text-muted">
        <Spinner size={32} />
      </div>
    );
  }
  if (loadError && !messages.length) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-1 px-6 text-center">
        <div className="text-fg">Não deu para carregar as mensagens.</div>
        <div className="text-sm text-muted">{loadError}</div>
      </div>
    );
  }

  return (
    <div className="relative h-full">
      <div
        ref={(node) => {
          scroller.current = node;
          setScrollEl(node);
        }}
        className="fz-timeline"
        role="log"
        aria-label="Mensagens"
        aria-live="polite"
        tabIndex={-1}
      >
        <div className="fz-timeline-inner">
          <div style={{ height: v.getTotalSize(), position: "relative", width: "100%" }}>
            {items.map((it) => {
              const row = rows[it.index]!;
              return (
                <div key={it.key} data-index={it.index} ref={v.measureElement} className="fz-vrow" style={{ transform: `translateY(${it.start}px)` }}>
                  {row.type === "day" ? (
                    <DayRow label={row.label} />
                  ) : (
                    <RowView row={row} group={group} ownJid={ownJid} avatar={chat?.avatarUrl ?? null} fresh={fresh.current.has(row.key)} />
                  )}
                </div>
              );
            })}
          </div>
        </div>
        {messages.length === 0 && !loading && (
          <div className="pointer-events-none absolute inset-0 flex items-end justify-center pb-10">
            <span className="fz-system-pill">Nenhuma mensagem ainda. Diga oi! 👋</span>
          </div>
        )}
      </div>

      {loadingOlder && (
        <div className="pointer-events-none absolute inset-x-0 top-3 flex justify-center">
          <span className="fz-float-pill">
            <Spinner size={16} /> Carregando mensagens anteriores…
          </span>
        </div>
      )}

      <AnimatePresence>
        {showFloat && floatLabel && !dayAtTop && !loadingOlder && (
          <motion.div
            className="pointer-events-none absolute inset-x-0 top-2.5 z-10 flex justify-center"
            initial={{ opacity: 0, y: -6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -4 }}
            transition={{ duration: 0.18 }}
          >
            <span className="fz-day-chip">{floatLabel}</span>
          </motion.div>
        )}
      </AnimatePresence>

      <AnimatePresence>
        {!isAtEnd && settled && (
          <motion.button
            type="button"
            className="fz-to-end"
            aria-label={unseen ? `Ir para o fim (${unseen} novas)` : "Ir para o fim"}
            title="Ir para o fim"
            initial={{ opacity: 0, scale: 0.8, y: 8 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={{ opacity: 0, scale: 0.8, y: 8 }}
            transition={{ type: "spring", stiffness: 500, damping: 30 }}
            onClick={() => v.scrollToEnd()}
          >
            <IconScrollDown size={22} />
            {unseen > 0 && !atEnd && <span className="fz-to-end-badge">{unseen > 99 ? "99+" : unseen}</span>}
          </motion.button>
        )}
      </AnimatePresence>
    </div>
  );
}

/** Uma linha. Memorizada: a rolagem redesenha a linha do tempo, não as linhas que já estão lá. */
const RowView = memo(function RowView({ row, group, ownJid, avatar, fresh }: { row: Extract<Row, { type: "msg" }>; group: boolean; ownJid: string | null; avatar: string | null; fresh: boolean }) {
  const message = useChatStore((s) => s.messages[row.index]);
  const album = useChatStore(useShallow((s) => (row.album ? row.album.map((i) => s.messages[i]!).filter(Boolean) : NO_ALBUM)));
  if (!message) return null;
  if (message.content.type === "system") return <SystemRow text={message.content.text} />;
  return <MessageBubble message={message} firstOfRun={row.firstOfRun} group={group} ownJid={ownJid} chatAvatar={avatar} fresh={fresh} album={row.album ? album : undefined} />;
});

const NO_ALBUM: Message[] = [];

/** Espera depois que a rolagem para, antes de pedir os downloads do que ficou na tela. */
const VISIBLE_SETTLE_MS = 220;
/** Mídia que acabou de chegar ao vivo: o backend já está baixando, a interface não pede de novo. */
const LIVE_GRACE_SECS = 20;

/**
 * Download pela tela (histórico): mídias não baixadas nas linhas visíveis que a regra deixa
 * baixar vão para a fila da loja (deduplicada, ~3 por vez; o que sai da tela sai da fila).
 */
function useVisibleDownloads(rows: Row[], messages: Message[], first: number, last: number, jid: string | null) {
  const settings = useSettings((s) => s.settings);
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (!jid || first < 0) return;
    const t = setTimeout(() => {
      const keys: MessageKey[] = [];
      const now = Date.now() / 1000;
      let waiting = false;
      // Do fim para o começo: o que está mais perto do fim (mais recente) baixa primeiro.
      for (let r = last; r >= first; r--) {
        const row = rows[r];
        if (!row || row.type !== "msg") continue;
        for (const i of row.album ?? [row.index]) {
          const m = messages[i];
          if (!m || m.content.type !== "media" || m.content.media.localUrl) continue;
          if (!shouldAutoDownload(m.content.media, settings, jid)) continue;
          if (now - m.timestamp < LIVE_GRACE_SECS) {
            waiting = true;
            continue;
          }
          keys.push(m.key);
        }
      }
      requestVisibleDownloads(keys);
      if (waiting) setTimeout(() => setTick((n) => n + 1), LIVE_GRACE_SECS * 1000);
    }, VISIBLE_SETTLE_MS);
    return () => clearTimeout(t);
  }, [rows, messages, first, last, jid, settings, tick]);
}
