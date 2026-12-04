//! Desenho das telas a partir do estado em [`App`].

use std::collections::BTreeMap;

use chrono::{DateTime, FixedOffset};
use emberzap_core::{
    ChatActivity, ChatKind, ConnectionState, MediaKind, Message, MessageContent, MessageStatus,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Paragraph};

use crate::app::{App, Compose, FlashKind, Focus, OpenChat, Popup, REACTIONS};
use crate::list::ChatRow;
use crate::qr;
use crate::text::{self, pad_right, truncate, width};

const ACCENT: Color = Color::Cyan;
const OWN: Color = Color::Green;
const DIM: Color = Color::DarkGray;
const SELECTED_BG: Color = Color::Indexed(238);
const SELECTED_BG_BLUR: Color = Color::Indexed(236);
const SENDER_COLORS: [Color; 8] = [
    Color::LightMagenta,
    Color::Yellow,
    Color::LightBlue,
    Color::LightRed,
    Color::Magenta,
    Color::LightCyan,
    Color::LightYellow,
    Color::Blue,
];
/// Abaixo disso só uma coluna cabe com conforto.
const TWO_COLUMNS_MIN: u16 = 70;
const INPUT_MAX_LINES: usize = 5;

pub fn draw(frame: &mut Frame, app: &mut App, now: &DateTime<FixedOffset>) {
    let [main, status] =
        Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(frame.area());
    if app.pairing_screen() {
        draw_pairing(frame, app, main);
    } else if main.width >= TWO_COLUMNS_MIN {
        let list_w = (main.width * 32 / 100).clamp(26, 44);
        let [left, right] =
            Layout::horizontal([Constraint::Length(list_w), Constraint::Min(1)]).areas(main);
        draw_list(frame, app, left, now);
        draw_conversation(frame, app, right, now);
    } else if app.open.is_none() || app.focus == Focus::List {
        draw_list(frame, app, main, now);
    } else {
        draw_conversation(frame, app, main, now);
    }
    draw_status(frame, app, status);
    match app.popup.clone() {
        Some(Popup::Help) => draw_help(frame, frame.area()),
        Some(Popup::ConfirmRevoke(_)) => draw_confirm(frame, frame.area()),
        Some(Popup::React { choice, .. }) => draw_react(frame, frame.area(), choice),
        None => {}
    }
}

fn panel(title: Line<'static>, focused: bool) -> Block<'static> {
    Block::bordered()
        .border_type(if focused {
            BorderType::Thick
        } else {
            BorderType::Rounded
        })
        .border_style(Style::new().fg(if focused { ACCENT } else { DIM }))
        .title(title)
}

fn dim() -> Style {
    Style::new().fg(DIM)
}

pub fn sender_color(jid: &str) -> Color {
    // FNV-1a: estável entre execuções, ao contrário do hasher padrão.
    let hash = jid.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    SENDER_COLORS[hash as usize % SENDER_COLORS.len()]
}

/// Linha com `left` à esquerda e `right` encostado à direita em `cols` colunas.
fn split_line(left: Vec<Span<'static>>, right: Vec<Span<'static>>, cols: usize) -> Line<'static> {
    let right_w: usize = right.iter().map(|s| width(&s.content)).sum();
    let room = cols.saturating_sub(right_w + 1);
    let mut used = 0;
    let mut spans = Vec::new();
    for span in left {
        let w = width(&span.content);
        if used + w <= room {
            used += w;
            spans.push(span);
        } else {
            let cut = truncate(&span.content, room - used);
            used += width(&cut);
            spans.push(Span::styled(cut, span.style));
            break;
        }
    }
    spans.push(Span::raw(" ".repeat(cols.saturating_sub(used + right_w))));
    spans.extend(right);
    Line::from(spans)
}

fn activity_label(app: &App, chat: &str, kind: ChatKind) -> Option<String> {
    let activity = app.activity.get(chat)?;
    let verb = match activity.activity {
        ChatActivity::Typing => "digitando…",
        ChatActivity::Recording => "gravando áudio…",
        ChatActivity::Idle => return None,
    };
    Some(if kind == ChatKind::Group {
        let who = app.store.display_name(&activity.participant);
        format!("{who} está {verb}")
    } else {
        verb.to_owned()
    })
}

// ----- lista de conversas -----

fn draw_list(frame: &mut Frame, app: &mut App, area: Rect, now: &DateTime<FixedOffset>) {
    let focused = app.focus == Focus::List && app.popup.is_none();
    let count = if app.chats.filter().is_empty() {
        format!(" Conversas ({}) ", app.chats.total_len())
    } else {
        format!(
            " Conversas ({}/{}) ",
            app.chats.visible_len(),
            app.chats.total_len()
        )
    };
    let block = panel(Line::from(count).style(Style::new().bold()), focused);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 4 || inner.height < 1 {
        return;
    }
    let cols = inner.width as usize;
    let mut lines: Vec<Line<'static>> = Vec::new();
    let show_search = app.searching || !app.chats.filter().is_empty();
    if show_search {
        let style = if app.searching {
            Style::new().fg(Color::Yellow)
        } else {
            dim()
        };
        let label = format!("/ {}", app.chats.filter());
        lines.push(Line::from(Span::styled(truncate(&label, cols), style)));
        if app.searching && focused {
            let x = inner.x + (width(&label).min(cols - 1)) as u16;
            frame.set_cursor_position(Position::new(x, inner.y));
        }
    }
    let rows_h = inner.height as usize - lines.len();
    let per_page = (rows_h / 2).max(1);
    if app.chats.visible_len() == 0 {
        let msg = if app.chats.total_len() == 0 {
            "Nenhuma conversa ainda.".to_owned()
        } else {
            format!("Nada encontrado para “{}”.", app.chats.filter())
        };
        lines.push(Line::from(Span::styled(truncate(&msg, cols), dim())));
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    }
    let selected = app.chats.selected_index().unwrap_or(0);
    if selected < app.list_offset {
        app.list_offset = selected;
    } else if selected >= app.list_offset + per_page {
        app.list_offset = selected + 1 - per_page;
    }
    app.list_offset = app
        .list_offset
        .min(app.chats.visible_len().saturating_sub(per_page));
    let open_jid = app.open.as_ref().map(|o| o.jid.clone());
    let rows: Vec<ChatRow> = app
        .chats
        .visible()
        .skip(app.list_offset)
        .take(per_page)
        .cloned()
        .collect();
    for (i, row) in rows.iter().enumerate() {
        let is_selected = app.list_offset + i == selected;
        let typing = activity_label(app, &row.jid, row.kind);
        let mut pair = chat_row_lines(row, cols, now, typing);
        let bg = if is_selected {
            Some(if focused {
                SELECTED_BG
            } else {
                SELECTED_BG_BLUR
            })
        } else if open_jid.as_deref() == Some(row.jid.as_str()) {
            Some(SELECTED_BG_BLUR)
        } else {
            None
        };
        if let Some(bg) = bg {
            for line in &mut pair {
                *line = std::mem::take(line).patch_style(Style::new().bg(bg));
            }
        }
        lines.extend(pair);
    }
    frame.render_widget(Paragraph::new(lines), inner);
}

pub fn chat_row_lines(
    row: &ChatRow,
    cols: usize,
    now: &DateTime<FixedOffset>,
    typing: Option<String>,
) -> [Line<'static>; 2] {
    let mut name = Vec::new();
    if row.pinned {
        name.push(Span::raw("📌 "));
    }
    let name_style = if row.unread > 0 {
        Style::new().bold()
    } else {
        Style::new()
    };
    name.push(Span::styled(row.name.clone(), name_style));
    let time_style = if row.unread > 0 {
        Style::new().fg(OWN)
    } else {
        dim()
    };
    let time = vec![Span::styled(text::list_time(row.last_ts, now), time_style)];
    let first = split_line(name, time, cols);

    let preview = match typing {
        Some(label) => Span::styled(label, Style::new().fg(OWN).italic()),
        None => Span::styled(row.preview.replace('\n', " "), dim()),
    };
    let mut badges = Vec::new();
    if row.muted {
        badges.push(Span::styled("🔇", dim()));
    }
    if row.unread > 0 {
        if !badges.is_empty() {
            badges.push(Span::raw(" "));
        }
        let count = if row.unread > 99 {
            "99+".to_owned()
        } else {
            row.unread.to_string()
        };
        let badge_bg = if row.muted { DIM } else { OWN };
        badges.push(Span::styled(
            format!(" {count} "),
            Style::new().bg(badge_bg).fg(Color::Black).bold(),
        ));
    }
    let second = split_line(vec![preview], badges, cols);
    [first, second]
}

// ----- conversa -----

fn conversation_title(app: &App, open: &OpenChat, now: &DateTime<FixedOffset>) -> Line<'static> {
    let name = app
        .chats
        .get(&open.jid)
        .map_or_else(|| app.store.display_name(&open.jid), |row| row.name.clone());
    let mut spans = vec![Span::styled(format!(" {name} "), Style::new().bold())];
    let subtitle = if let Some(label) = activity_label(app, &open.jid, open.kind) {
        Some(Span::styled(label, Style::new().fg(OWN).italic()))
    } else if let Some((online, last_seen)) = app.presence.get(&open.jid) {
        if *online {
            Some(Span::styled("online", Style::new().fg(OWN)))
        } else {
            last_seen.map(|ts| {
                Span::styled(
                    format!(
                        "visto por último {} às {}",
                        text::day_label(ts, now),
                        text::message_time(ts, now)
                    ),
                    dim(),
                )
            })
        }
    } else if open.kind == ChatKind::Group {
        Some(Span::styled("grupo", dim()))
    } else {
        None
    };
    if let Some(subtitle) = subtitle {
        spans.push(subtitle);
        spans.push(Span::raw(" "));
    }
    Line::from(spans)
}

fn draw_conversation(frame: &mut Frame, app: &mut App, area: Rect, now: &DateTime<FixedOffset>) {
    let Some(open) = app.open.as_ref() else {
        let block = panel(Line::from(" emberzap "), false);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        let lines = vec![
            Line::from(""),
            Line::from(Span::styled(
                app.title.clone(),
                Style::new().fg(ACCENT).bold(),
            ))
            .centered(),
            Line::from(""),
            Line::from("Escolha uma conversa à esquerda e tecle Enter.").centered(),
            Line::from(Span::styled("? mostra todos os atalhos", dim())).centered(),
        ];
        frame.render_widget(Paragraph::new(lines), inner);
        return;
    };

    let input_inner_w = area.width.saturating_sub(2) as usize;
    let (input_lines, cursor) =
        text::layout_input(app.input.text(), app.input.cursor(), input_inner_w);
    let compose_lines = usize::from(matches!(app.compose, Compose::Reply { .. }));
    let visible_input = input_lines.len().clamp(1, INPUT_MAX_LINES);
    let input_h = (visible_input + compose_lines + 2) as u16;
    let [messages_area, input_area] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(input_h)]).areas(area);

    // Mensagens.
    let focused = app.focus == Focus::Messages && app.popup.is_none();
    let title = conversation_title(app, open, now);
    let block = panel(title, focused);
    let inner = block.inner(messages_area);
    frame.render_widget(block, messages_area);
    let (lines, ranges) = message_lines(open, inner.width as usize, now, focused);
    let height = inner.height as usize;
    let total = lines.len();
    let max_scroll = total.saturating_sub(height);
    let mut scroll = open.scroll.min(max_scroll);
    match open.selected.and_then(|i| ranges.get(i)) {
        Some(&(start, end)) => {
            if end > scroll + height {
                scroll = end.saturating_sub(height);
            }
            if start < scroll {
                scroll = start;
            }
        }
        None => scroll = max_scroll,
    }
    let pad = height.saturating_sub(total);
    let mut shown: Vec<Line<'static>> = vec![Line::from(""); pad];
    shown.extend(lines.into_iter().skip(scroll).take(height));
    frame.render_widget(Paragraph::new(shown), inner);
    if let Some(open) = app.open.as_mut() {
        open.scroll = scroll;
    }

    // Campo de digitação.
    let focused = app.focus == Focus::Input && app.popup.is_none();
    let title = match &app.compose {
        Compose::Normal => Line::from(" Mensagem "),
        Compose::Reply { who, .. } => Line::from(vec![
            Span::raw(" Respondendo a "),
            Span::styled(who.clone(), Style::new().bold()),
            Span::styled(" (Esc cancela) ", dim()),
        ]),
        Compose::Edit { .. } => Line::from(vec![
            Span::styled(" Editando mensagem ", Style::new().fg(Color::Yellow)),
            Span::styled("(Esc cancela) ", dim()),
        ]),
    };
    let block = panel(title, focused);
    let inner = block.inner(input_area);
    frame.render_widget(block, input_area);
    let mut lines: Vec<Line<'static>> = Vec::new();
    if let Compose::Reply { preview, .. } = &app.compose {
        lines.push(Line::from(Span::styled(
            truncate(&format!("┃ {preview}"), input_inner_w),
            dim().italic(),
        )));
    }
    let first_input = cursor.0.saturating_sub(visible_input - 1);
    if app.input.text().is_empty() {
        lines.push(Line::from(Span::styled(
            truncate(
                "Escreva uma mensagem… (Enter envia, Alt+Enter quebra linha)",
                input_inner_w,
            ),
            dim(),
        )));
    } else {
        lines.extend(
            input_lines
                .iter()
                .skip(first_input)
                .take(visible_input)
                .map(|l| Line::from(l.clone())),
        );
    }
    frame.render_widget(Paragraph::new(lines), inner);
    if focused {
        let x = inner.x + cursor.1.min(input_inner_w.saturating_sub(1)) as u16;
        let y = inner.y + (compose_lines + cursor.0 - first_input) as u16;
        frame.set_cursor_position(Position::new(x, y));
    }
}

fn status_icon(status: MessageStatus) -> Span<'static> {
    match status {
        MessageStatus::Failed => Span::styled("✗ falhou", Style::new().fg(Color::Red)),
        MessageStatus::Pending => Span::styled("◷", dim()),
        MessageStatus::Sent => Span::styled("✓", dim()),
        MessageStatus::Delivered => Span::styled("✓✓", dim()),
        MessageStatus::Read | MessageStatus::Played => {
            Span::styled("✓✓", Style::new().fg(Color::LightBlue))
        }
    }
}

fn media_label(message: &Message, selected: bool) -> String {
    let MessageContent::Media(media) = &message.content else {
        return message.content.preview();
    };
    let mut label = message.content.preview();
    match media.kind {
        MediaKind::Voice | MediaKind::Audio | MediaKind::Video => {
            if let Some(secs) = media.duration_secs {
                label.push_str(&format!(" {}:{:02}", secs / 60, secs % 60));
            }
        }
        MediaKind::Document => {
            if let Some(size) = media.size {
                label.push_str(&format!(" · {}", text::file_size(size)));
            }
        }
        _ => {}
    }
    let mut out = format!("[{label}]");
    if selected {
        out.push_str(if media.local_path.is_some() {
            "  o: abrir"
        } else {
            "  o: baixar e abrir"
        });
    }
    out
}

/// Linhas da conversa e, para cada mensagem, a faixa de linhas que ocupa.
pub fn message_lines(
    open: &OpenChat,
    cols: usize,
    now: &DateTime<FixedOffset>,
    focused: bool,
) -> (Vec<Line<'static>>, Vec<(usize, usize)>) {
    let body_w = cols.saturating_sub(4).max(1);
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut ranges = Vec::with_capacity(open.messages.len());
    lines.push(
        Line::from(Span::styled(
            if open.has_more {
                "PgUp carrega mensagens anteriores"
            } else {
                "início da conversa"
            },
            dim(),
        ))
        .centered(),
    );
    let mut last_day = None;
    for (index, message) in open.messages.iter().enumerate() {
        let day = text::day_key(message.timestamp, now);
        if day != last_day {
            last_day = day;
            let label = format!("── {} ──", text::day_label(message.timestamp, now));
            lines.push(Line::from(Span::styled(label, dim())).centered());
        }
        let selected = open.selected == Some(index);
        let start = lines.len();
        let marker = if selected {
            Span::styled(
                "▌ ",
                Style::new().fg(if focused { Color::Yellow } else { DIM }),
            )
        } else {
            Span::raw("  ")
        };
        let indent = || Span::raw("  ");

        if let MessageContent::System(text) = &message.content {
            for part in text::wrap(text, body_w) {
                lines.push(
                    Line::from(vec![marker.clone(), Span::styled(part, dim().italic())]).centered(),
                );
            }
            ranges.push((start, lines.len()));
            continue;
        }

        let (name, color) = if message.key.from_me {
            ("Você".to_owned(), OWN)
        } else {
            let name = open
                .name_of(&message.sender)
                .map(str::to_owned)
                .or_else(|| message.sender_name.clone())
                .unwrap_or_else(|| format!("+{}", emberzap_core::jid_user(&message.sender)));
            (name, sender_color(&message.sender))
        };
        let mut header = vec![
            marker.clone(),
            Span::styled(
                truncate(&name, body_w.saturating_sub(16)),
                Style::new().fg(color).bold(),
            ),
            Span::styled(
                format!("  {}", text::message_time(message.timestamp, now)),
                dim(),
            ),
        ];
        if message.key.from_me && !matches!(message.content, MessageContent::Revoked) {
            header.push(Span::raw(" "));
            header.push(status_icon(message.status));
        }
        if message.edited {
            header.push(Span::styled(" · editada", dim().italic()));
        }
        lines.push(Line::from(header));

        let gutter = || {
            if selected { marker.clone() } else { indent() }
        };
        if let Some(quoted) = &message.quoted {
            let who = open.name_of(&quoted.sender).map_or_else(
                || format!("+{}", emberzap_core::jid_user(&quoted.sender)),
                str::to_owned,
            );
            let who = if open
                .messages
                .iter()
                .any(|m| m.key.id == quoted.id && m.key.from_me)
            {
                "Você".to_owned()
            } else {
                who
            };
            let quote = truncate(
                &format!("{who}: {}", quoted.preview.replace('\n', " ")),
                body_w - 2,
            );
            lines.push(Line::from(vec![
                gutter(),
                Span::raw("  "),
                Span::styled("┃ ", Style::new().fg(sender_color(&quoted.sender))),
                Span::styled(quote, dim()),
            ]));
        }

        let (body, style) = match &message.content {
            MessageContent::Text(text) => (text.clone(), Style::new()),
            MessageContent::Media(_) => (
                media_label(message, selected),
                Style::new().fg(Color::LightMagenta),
            ),
            MessageContent::Location { .. } => {
                let mut label = format!("[{}]", message.content.preview());
                if selected {
                    label.push_str("  o: abrir mapa");
                }
                (label, Style::new().fg(Color::LightMagenta))
            }
            MessageContent::ContactCard { .. } => (
                format!("[{}]", message.content.preview()),
                Style::new().fg(Color::LightMagenta),
            ),
            MessageContent::Revoked => (message.content.preview(), dim().italic()),
            MessageContent::Unsupported(_) => (message.content.preview(), dim()),
            MessageContent::System(_) => (String::new(), Style::new()),
        };
        for part in text::wrap(&body, body_w) {
            lines.push(Line::from(vec![
                gutter(),
                Span::raw("  "),
                Span::styled(part, style),
            ]));
        }

        if !message.reactions.is_empty() {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            let mut order: Vec<&str> = Vec::new();
            for reaction in &message.reactions {
                let entry = counts.entry(reaction.emoji.as_str()).or_insert(0);
                if *entry == 0 {
                    order.push(reaction.emoji.as_str());
                }
                *entry += 1;
            }
            let summary = order
                .iter()
                .map(|emoji| match counts.get(emoji) {
                    Some(&n) if n > 1 => format!("{emoji} {n}"),
                    _ => (*emoji).to_owned(),
                })
                .collect::<Vec<_>>()
                .join("  ");
            lines.push(Line::from(vec![
                gutter(),
                Span::raw("  "),
                Span::styled(truncate(&summary, body_w), Style::new().fg(Color::Gray)),
            ]));
        }
        ranges.push((start, lines.len()));
        lines.push(Line::from(""));
    }
    (lines, ranges)
}

// ----- barra de status -----

fn connection_label(state: &ConnectionState) -> Span<'static> {
    match state {
        ConnectionState::Starting => Span::styled(" ◌ Iniciando… ", Style::new().fg(Color::Yellow)),
        ConnectionState::WaitingForQr { .. } => {
            Span::styled(" ◌ Aguardando pareamento ", Style::new().fg(Color::Yellow))
        }
        ConnectionState::PairingCode { .. } => Span::styled(
            " ◌ Aguardando código no telefone ",
            Style::new().fg(Color::Yellow),
        ),
        ConnectionState::Connecting => {
            Span::styled(" ◌ Conectando… ", Style::new().fg(Color::Yellow))
        }
        ConnectionState::Syncing => Span::styled(
            " ◐ Sincronizando histórico… ",
            Style::new().fg(Color::Yellow),
        ),
        ConnectionState::Online => Span::styled(" ● Online ", Style::new().fg(OWN)),
        ConnectionState::Offline { reason } => Span::styled(
            format!(" ○ Desconectado: {reason} "),
            Style::new().fg(Color::Red),
        ),
        ConnectionState::LoggedOut => Span::styled(
            " ○ Sessão encerrada — reinicie para parear de novo ",
            Style::new().fg(Color::Red),
        ),
    }
}

fn hints(app: &App) -> &'static str {
    if app.pairing_screen() {
        return "p número · F1 ajuda · Ctrl+C sai";
    }
    match app.focus {
        Focus::List if app.searching => "digite para filtrar · Enter abre · Esc limpa",
        Focus::List => "Enter abre · / busca · Tab foco · ? ajuda · q sai",
        Focus::Messages => "r responde · e reage · d apaga · E edita · o mídia · Esc volta",
        Focus::Input => "Enter envia · Alt+Enter linha · Tab mensagens · Esc volta",
    }
}

fn draw_status(frame: &mut Frame, app: &App, area: Rect) {
    let cols = area.width as usize;
    let mut left = vec![connection_label(&app.connection)];
    if let Some(flash) = &app.flash {
        let style = match flash.kind {
            FlashKind::Error => Style::new().fg(Color::White).bg(Color::Red),
            FlashKind::Info => Style::new().fg(Color::Black).bg(Color::Yellow),
        };
        left.push(Span::raw(" "));
        left.push(Span::styled(format!(" {} ", flash.text), style));
    }
    let hint = hints(app);
    let left_w: usize = left.iter().map(|s| width(&s.content)).sum();
    let right = if left_w + width(hint) + 2 <= cols {
        vec![Span::styled(format!("{hint} "), dim())]
    } else {
        Vec::new()
    };
    let line = split_line(left, right, cols);
    frame.render_widget(
        Paragraph::new(line).style(Style::new().bg(Color::Indexed(235))),
        area,
    );
}

// ----- pareamento -----

fn draw_pairing(frame: &mut Frame, app: &App, area: Rect) {
    let block = panel(
        Line::from(" Conectar ao WhatsApp ").style(Style::new().bold()),
        true,
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let remaining = app.pairing_remaining().unwrap_or(0);
    let mut info: Vec<Line<'static>> = Vec::new();
    let qr_rows = match &app.connection {
        ConnectionState::WaitingForQr { code, .. } => {
            info.extend([
                Line::from(Span::styled(
                    "Conecte o EmberZap ao seu WhatsApp",
                    Style::new().bold(),
                )),
                Line::from(""),
                Line::from("1. Abra o WhatsApp no telefone"),
                Line::from("2. Toque em ⋮ Mais opções ou em Configurações"),
                Line::from("3. Dispositivos conectados → Conectar dispositivo"),
                Line::from("4. Aponte a câmera para o código ao lado"),
                Line::from(""),
                Line::from(Span::styled(
                    format!("O código expira em {remaining} s"),
                    dim(),
                )),
            ]);
            qr::lines(code).ok()
        }
        ConnectionState::PairingCode { code, .. } => {
            let spaced: String = code
                .chars()
                .map(|c| c.to_string())
                .collect::<Vec<_>>()
                .join(" ");
            info.extend([
                Line::from(Span::styled(
                    "Digite este código no telefone:",
                    Style::new().bold(),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    format!("  {spaced}  "),
                    Style::new().fg(Color::Black).bg(ACCENT).bold(),
                )),
                Line::from(""),
                Line::from("WhatsApp → Dispositivos conectados → Conectar dispositivo"),
                Line::from("→ Conectar com número de telefone"),
                Line::from(""),
                Line::from(Span::styled(format!("Expira em {remaining} s"), dim())),
            ]);
            None
        }
        _ => None,
    };
    info.push(Line::from(""));
    let mut phone_cursor = None;
    if let Some(phone) = &app.phone_entry {
        info.push(Line::from("Número com DDI e DDD (ex.: 55 11 91234-5678):"));
        let prefix = "> ";
        phone_cursor = Some((
            info.len(),
            width(prefix) + width(&phone.text()[..phone.cursor()]),
        ));
        info.push(Line::from(vec![
            Span::styled(prefix, Style::new().fg(ACCENT)),
            Span::raw(phone.text().to_owned()),
        ]));
        info.push(Line::from(Span::styled(
            "Enter confirma · Esc cancela",
            dim(),
        )));
    } else {
        info.push(Line::from(vec![
            Span::styled("p", Style::new().fg(ACCENT).bold()),
            Span::raw("  conectar com número de telefone"),
        ]));
        info.push(Line::from(vec![
            Span::styled("q", Style::new().fg(ACCENT).bold()),
            Span::raw("  sair"),
        ]));
    }

    let info_w = info.iter().map(Line::width).max().unwrap_or(0) as u16;
    let info_h = info.len() as u16;
    let mut text_area = inner;
    if let Some(rows) = qr_rows {
        let qr_w = rows.first().map_or(0, |r| width(r)) as u16;
        let qr_h = rows.len() as u16;
        let qr_style = Style::new()
            .fg(Color::Rgb(0, 0, 0))
            .bg(Color::Rgb(255, 255, 255));
        let qr_lines: Vec<Line<'static>> = rows
            .into_iter()
            .map(|r| Line::from(Span::styled(r, qr_style)))
            .collect();
        if inner.width >= qr_w + 3 + info_w.min(40) && inner.height >= qr_h {
            let top = inner.y + (inner.height - qr_h) / 2;
            let qr_area = Rect::new(inner.x + 1, top, qr_w, qr_h);
            frame.render_widget(Paragraph::new(qr_lines), qr_area);
            text_area = Rect::new(
                inner.x + qr_w + 4,
                inner.y,
                inner.width.saturating_sub(qr_w + 4),
                inner.height,
            );
        } else if inner.width >= qr_w && inner.height >= qr_h + info_h {
            let left = inner.x + (inner.width - qr_w) / 2;
            frame.render_widget(
                Paragraph::new(qr_lines),
                Rect::new(left, inner.y, qr_w, qr_h),
            );
            text_area = Rect::new(
                inner.x,
                inner.y + qr_h + 1,
                inner.width,
                inner.height - qr_h - 1,
            );
        } else {
            info.insert(
                0,
                Line::from(Span::styled(
                    format!(
                        "Terminal pequeno para o QR (precisa de {qr_w}×{}); aumente a janela ou use p.",
                        qr_h + 2
                    ),
                    Style::new().fg(Color::Yellow),
                )),
            );
            phone_cursor = phone_cursor.map(|(row, col)| (row + 1, col));
        }
    }
    let top_pad = text_area.height.saturating_sub(info.len() as u16) / 2;
    let text_area = Rect::new(
        text_area.x,
        text_area.y + top_pad,
        text_area.width,
        text_area.height.saturating_sub(top_pad),
    );
    frame.render_widget(Paragraph::new(info), text_area);
    if let Some((row, col)) = phone_cursor
        && app.popup.is_none()
    {
        let y = text_area.y + row as u16;
        if y < text_area.bottom() {
            frame.set_cursor_position(Position::new(text_area.x + col as u16, y));
        }
    }
}

// ----- janelas -----

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect::new(
        area.x + (area.width - w) / 2,
        area.y + (area.height - h) / 2,
        w,
        h,
    )
}

const HELP: &[(&str, &str)] = &[
    (
        "Tab / Shift+Tab",
        "alterna foco: lista → mensagem → conversa",
    ),
    ("↑↓ j k", "navega"),
    ("Enter", "abre a conversa / envia"),
    ("Alt+Enter, Ctrl+J", "quebra linha no texto"),
    ("/", "busca na lista de conversas"),
    ("PgUp", "carrega mensagens anteriores"),
    ("Esc", "volta / cancela"),
    ("", ""),
    ("Com uma mensagem selecionada:", ""),
    ("r", "responder"),
    ("e", "reagir"),
    ("d", "apagar para todos (só suas)"),
    ("E", "editar (só suas)"),
    ("o ou Enter", "baixar e abrir mídia / mapa"),
    ("", ""),
    ("?  ou F1", "esta ajuda"),
    ("q ou Ctrl+C", "sair"),
];

fn draw_help(frame: &mut Frame, area: Rect) {
    let rect = centered(area, 64, HELP.len() as u16 + 4);
    frame.render_widget(Clear, rect);
    let block = panel(Line::from(" Atalhos ").style(Style::new().bold()), true);
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let mut lines: Vec<Line<'static>> = HELP
        .iter()
        .map(|(keys, what)| {
            if what.is_empty() {
                Line::from(Span::styled((*keys).to_owned(), dim()))
            } else {
                Line::from(vec![
                    Span::styled(pad_right(keys, 20), Style::new().fg(ACCENT).bold()),
                    Span::raw((*what).to_owned()),
                ])
            }
        })
        .collect();
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled("qualquer tecla fecha", dim())).centered());
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_confirm(frame: &mut Frame, area: Rect) {
    let rect = centered(area, 44, 6);
    frame.render_widget(Clear, rect);
    let block = panel(
        Line::from(" Apagar mensagem ").style(Style::new().bold()),
        true,
    )
    .border_style(Style::new().fg(Color::Red));
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let lines = vec![
        Line::from("Apagar esta mensagem para todos?").centered(),
        Line::from(""),
        Line::from(vec![
            Span::styled("[s]", Style::new().fg(Color::Red).bold()),
            Span::raw(" sim     "),
            Span::styled("[n]", Style::new().fg(ACCENT).bold()),
            Span::raw(" não"),
        ])
        .centered(),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

fn draw_react(frame: &mut Frame, area: Rect, choice: usize) {
    let rect = centered(area, 40, 6);
    frame.render_widget(Clear, rect);
    let block = panel(Line::from(" Reagir ").style(Style::new().bold()), true);
    let inner = block.inner(rect);
    frame.render_widget(block, rect);
    let mut spans = Vec::new();
    for (i, emoji) in REACTIONS.iter().chain(std::iter::once(&"✕")).enumerate() {
        let style = if i == choice {
            Style::new().bg(ACCENT).fg(Color::Black)
        } else {
            Style::new()
        };
        let cell = if width(emoji) == 1 {
            format!(" {emoji}  ")
        } else {
            format!(" {emoji} ")
        };
        spans.push(Span::styled(cell, style));
    }
    let lines = vec![
        Line::from(spans).centered(),
        Line::from(""),
        Line::from(Span::styled("←→ escolhe · Enter reage · ✕ remove", dim())).centered(),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::tests::{key, test_app};
    use chrono::TimeZone;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::crossterm::event::KeyCode;

    /// 18/11/2026 15:00 em Brasília.
    pub fn now() -> DateTime<FixedOffset> {
        FixedOffset::west_opt(3 * 3600)
            .and_then(|tz| tz.with_ymd_and_hms(2026, 11, 18, 15, 0, 0).single())
            .expect("data fixa válida")
    }

    pub fn now_ts() -> i64 {
        now().timestamp()
    }

    /// Texto do buffer como o terminal mostraria (células cobertas por um
    /// caractere largo são puladas).
    pub fn buffer_text(buffer: &Buffer) -> String {
        let area = buffer.area;
        let mut out = String::new();
        for y in 0..area.height {
            let mut skip = 0;
            let mut line = String::new();
            for x in 0..area.width {
                let symbol = buffer[(x, y)].symbol();
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                skip = width(symbol).saturating_sub(1);
                line.push_str(symbol);
            }
            out.push_str(line.trim_end());
            out.push('\n');
        }
        out
    }

    fn render(app: &mut App, w: u16, h: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("terminal de teste");
        terminal
            .draw(|frame| draw(frame, app, &now()))
            .expect("desenho");
        buffer_text(terminal.backend().buffer())
    }

    #[test]
    fn main_screen_snapshot() {
        let (mut app, _rx) = test_app();
        let ana = app.chats.visible().position(|r| r.name == "Ana Souza");
        app.chats.move_by(ana.unwrap_or_default() as isize);
        app.handle_key(key(KeyCode::Enter), false);
        let screen = render(&mut app, 110, 32);
        println!("{screen}");
        assert!(screen.contains("Conversas (6)"));
        assert!(screen.contains("📌 Família Conceição"));
        assert!(screen.contains("Ana Souza"));
        assert!(screen.contains("Vou sim! Levo o bolo 🎂"));
        assert!(screen.contains("✓✓ · editada"));
        assert!(screen.contains("┃ Ana Souza: Oi! Você vem no sábado?"));
        assert!(screen.contains("[📷 Foto: olha o lugar]"));
        assert!(screen.contains("── ontem ──"));
        assert!(screen.contains("● Online"));
        assert!(screen.contains("ontem"));
    }

    #[test]
    fn rows_fit_width_with_emoji() {
        let (mut app, _rx) = test_app();
        let screen = render(&mut app, 80, 20);
        for line in screen.lines() {
            assert!(width(line) <= 80, "linha larga demais: {line}");
        }
        assert!(screen.contains(" 12 "), "contador de não lidas da família");
    }

    #[test]
    fn group_shows_sender_names_and_reactions() {
        let (mut app, _rx) = test_app();
        app.handle_key(key(KeyCode::Enter), false);
        let screen = render(&mut app, 110, 40);
        assert!(screen.contains("Bruno"));
        assert!(screen.contains("~Tio Zé"));
        assert!(screen.contains("👍 2"));
        assert!(screen.contains("[🎤 Mensagem de voz 0:14]"));
        assert!(screen.contains("Família Conceição 🏡 grupo"));
    }

    #[test]
    fn pairing_screen_draws_qr() {
        let (mut app, _rx) = test_app();
        app.handle_event(emberzap_core::Event::Connection(
            ConnectionState::WaitingForQr {
                code: "2@abc,def,ghi".into(),
                expires_in_secs: 60,
            },
        ));
        let screen = render(&mut app, 100, 30);
        println!("{screen}");
        assert!(screen.contains("Conectar ao WhatsApp"));
        assert!(screen.contains('█'));
        assert!(screen.contains("conectar com número de telefone"));
        app.handle_key(key(KeyCode::Char('p')), false);
        let screen = render(&mut app, 100, 30);
        assert!(screen.contains("Número com DDI e DDD"));
    }

    #[test]
    fn narrow_terminal_shows_single_pane() {
        let (mut app, _rx) = test_app();
        app.handle_key(key(KeyCode::Enter), false);
        let screen = render(&mut app, 50, 20);
        assert!(!screen.contains("Conversas ("));
        assert!(screen.contains("Mensagem"));
    }

    #[test]
    fn help_popup() {
        let (mut app, _rx) = test_app();
        app.handle_key(key(KeyCode::Char('?')), false);
        let screen = render(&mut app, 100, 30);
        assert!(screen.contains("Atalhos"));
        assert!(screen.contains("apagar para todos"));
    }
}
