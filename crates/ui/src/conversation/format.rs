//! Formatação do WhatsApp (`*negrito*`, `_itálico_`, `~tachado~`, `` `mono` ``,
//! ```` ```bloco``` ````) e detecção de links.

use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub mono: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
    /// URL pronta para abrir (com esquema), quando o trecho é um link.
    pub link: Option<String>,
}

/// Quebra o texto em trechos com estilo. Os marcadores consumidos somem do
/// resultado; marcadores sem par ficam como texto comum.
pub fn parse(text: &str) -> Vec<Span> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let links = find_links(text);
    let link_at = |byte: usize| links.iter().find(|link| link.range.contains(&byte));

    let mut out = Out::default();
    // Cada entrada: marcador, índice (em `chars`) do fechamento.
    let mut stack: Vec<(Marker, usize)> = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        let (byte, c) = chars[i];

        if let Some(&(marker, close)) = stack.last()
            && close == i
        {
            stack.pop();
            i += marker.len();
            continue;
        }

        let in_link = link_at(byte);
        if in_link.is_none()
            && let Some(marker) = Marker::at(&chars, i)
            && !stack.iter().any(|(open, _)| *open == marker)
        {
            let limit = stack.last().map_or(chars.len(), |&(_, close)| close);
            if let Some(close) = find_close(&chars, i, marker, limit, &links) {
                if marker.is_raw() {
                    let style = Style {
                        mono: true,
                        ..current_style(&stack)
                    };
                    let start = i + marker.len();
                    for &(_, raw) in &chars[start..close] {
                        out.push(raw, style, None);
                    }
                    i = close + marker.len();
                } else {
                    stack.push((marker, close));
                    i += marker.len();
                }
                continue;
            }
        }

        out.push(
            c,
            current_style(&stack),
            in_link.map(|link| link.url.as_str()),
        );
        i += 1;
    }
    out.spans
}

/// Texto sem os marcadores, para copiar ou medir.
pub fn plain(spans: &[Span]) -> String {
    spans.iter().map(|span| span.text.as_str()).collect()
}

#[derive(Default)]
struct Out {
    spans: Vec<Span>,
}

impl Out {
    fn push(&mut self, c: char, style: Style, link: Option<&str>) {
        if let Some(last) = self.spans.last_mut()
            && last.style == style
            && last.link.as_deref() == link
        {
            last.text.push(c);
            return;
        }
        self.spans.push(Span {
            text: c.to_string(),
            style,
            link: link.map(str::to_owned),
        });
    }
}

fn current_style(stack: &[(Marker, usize)]) -> Style {
    let mut style = Style::default();
    for (marker, _) in stack {
        match marker {
            Marker::Bold => style.bold = true,
            Marker::Italic => style.italic = true,
            Marker::Strike => style.strike = true,
            Marker::Code | Marker::Block => style.mono = true,
        }
    }
    style
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    Bold,
    Italic,
    Strike,
    /// `` `x` ``: conteúdo literal, sem formatação interna.
    Code,
    /// ```` ```x``` ````: literal e pode atravessar linhas.
    Block,
}

impl Marker {
    fn at(chars: &[(usize, char)], i: usize) -> Option<Self> {
        let c = chars[i].1;
        match c {
            '*' => Some(Self::Bold),
            '_' => Some(Self::Italic),
            '~' => Some(Self::Strike),
            '`' if is_triple(chars, i) => Some(Self::Block),
            '`' => Some(Self::Code),
            _ => None,
        }
    }

    fn len(self) -> usize {
        match self {
            Self::Block => 3,
            _ => 1,
        }
    }

    fn char(self) -> char {
        match self {
            Self::Bold => '*',
            Self::Italic => '_',
            Self::Strike => '~',
            Self::Code | Self::Block => '`',
        }
    }

    fn is_raw(self) -> bool {
        matches!(self, Self::Code | Self::Block)
    }
}

fn is_triple(chars: &[(usize, char)], i: usize) -> bool {
    chars
        .get(i..i + 3)
        .is_some_and(|w| w.iter().all(|&(_, c)| c == '`'))
}

/// Procura o fechamento de `marker` aberto em `open`, antes de `limit`.
/// Segue as regras do WhatsApp: a abertura não pode vir colada em letra ou
/// número nem ser seguida de espaço; o fechamento não pode ser precedido de
/// espaço nem seguido de letra ou número; o conteúdo não fica vazio e, salvo
/// o bloco de três crases, não atravessa linhas.
fn find_close(
    chars: &[(usize, char)],
    open: usize,
    marker: Marker,
    limit: usize,
    links: &[Link],
) -> Option<usize> {
    let len = marker.len();
    if open > 0 && chars[open - 1].1.is_alphanumeric() {
        return None;
    }
    let first = open + len;
    let next = chars.get(first)?.1;
    if next.is_whitespace() {
        return None;
    }

    let mut j = first + 1;
    while j + len <= limit {
        let (byte, c) = chars[j];
        if c == '\n' && marker != Marker::Block {
            return None;
        }
        let is_candidate = c == marker.char()
            && match marker {
                Marker::Block => is_triple(chars, j),
                Marker::Code => !is_triple(chars, j),
                _ => true,
            }
            && !links.iter().any(|link| link.range.contains(&byte));
        if is_candidate {
            let before = chars[j - 1].1;
            let after = chars.get(j + len).map(|&(_, c)| c);
            if !before.is_whitespace() && !after.is_some_and(char::is_alphanumeric) {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Link {
    range: Range<usize>,
    url: String,
}

/// Links `http(s)://…` e `www.…`, sem a pontuação final que costuma colar
/// neles ("veja www.site.com.").
fn find_links(text: &str) -> Vec<Link> {
    let mut links = Vec::new();
    let mut search_from = 0;
    while search_from < text.len() {
        let rest = &text[search_from..];
        let Some((offset, scheme_len)) = next_link_start(rest) else {
            break;
        };
        let start = search_from + offset;
        let boundary_ok = text[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric() && c != '@' && c != '.');
        let tail = &text[start..];
        let mut end = start
            + tail
                .char_indices()
                .find(|&(_, c)| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
                .map_or(tail.len(), |(i, _)| i);
        end = trim_link_end(text, start, end);

        if boundary_ok && end > start + scheme_len + 1 {
            let raw = &text[start..end];
            let url = if scheme_len == 0 || raw.to_ascii_lowercase().starts_with("www.") {
                format!("https://{raw}")
            } else {
                raw.to_owned()
            };
            links.push(Link {
                range: start..end,
                url,
            });
            search_from = end;
        } else {
            search_from = start + tail.chars().next().map_or(1, char::len_utf8);
        }
    }
    links
}

/// Posição do próximo começo de link e o tamanho do prefixo obrigatório.
fn next_link_start(text: &str) -> Option<(usize, usize)> {
    let lower = text.to_ascii_lowercase();
    ["https://", "http://", "www."]
        .iter()
        .filter_map(|prefix| lower.find(prefix).map(|at| (at, prefix.len())))
        .min_by_key(|&(at, _)| at)
}

fn trim_link_end(text: &str, start: usize, mut end: usize) -> usize {
    loop {
        let Some(last) = text[start..end].chars().next_back() else {
            return end;
        };
        let trim = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '~' => true,
            ')' => {
                let slice = &text[start..end];
                slice.matches('(').count() < slice.matches(')').count()
            }
            _ => false,
        };
        if !trim {
            return end;
        }
        end -= last.len_utf8();
    }
}

/// Mensagem só com até três emoji, que o WhatsApp mostra em tamanho grande.
pub fn is_emoji_only(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let mut count = 0;
    let mut prev_joiner = false;
    // Bandeiras são pares de indicadores regionais e contam como um emoji.
    let mut open_flag = false;
    for c in trimmed.chars() {
        match c {
            '\u{200d}' => prev_joiner = true,
            '\u{fe0f}' | '\u{fe0e}' | '\u{20e3}' => {}
            '\u{1f3fb}'..='\u{1f3ff}' => {}
            '\u{e0020}'..='\u{e007f}' => {}
            c if c.is_whitespace() => {}
            '\u{1f1e6}'..='\u{1f1ff}' => {
                if open_flag {
                    open_flag = false;
                } else {
                    open_flag = true;
                    count += 1;
                }
            }
            c if is_emoji_char(c) => {
                if !prev_joiner {
                    count += 1;
                }
                prev_joiner = false;
                open_flag = false;
            }
            _ => return false,
        }
    }
    (1..=3).contains(&count)
}

fn is_emoji_char(c: char) -> bool {
    matches!(c as u32,
        0x1f000..=0x1faff | 0x2600..=0x27bf | 0x2300..=0x23ff | 0x2b00..=0x2bff
        | 0x3030 | 0x303d | 0x3297 | 0x3299 | 0x00a9 | 0x00ae
        | 0x2122 | 0x2139 | 0x2194..=0x21aa)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str, style: Style) -> Span {
        Span {
            text: text.to_owned(),
            style,
            link: None,
        }
    }

    const PLAIN: Style = Style {
        bold: false,
        italic: false,
        strike: false,
        mono: false,
    };
    const BOLD: Style = Style {
        bold: true,
        ..PLAIN
    };
    const ITALIC: Style = Style {
        italic: true,
        ..PLAIN
    };
    const MONO: Style = Style {
        mono: true,
        ..PLAIN
    };

    #[test]
    fn simple_markers() {
        assert_eq!(
            parse("um *dois* três"),
            vec![span("um ", PLAIN), span("dois", BOLD), span(" três", PLAIN)]
        );
        assert_eq!(parse("_oi_"), vec![span("oi", ITALIC)]);
        assert_eq!(
            parse("~riscado~"),
            vec![span(
                "riscado",
                Style {
                    strike: true,
                    ..PLAIN
                }
            )]
        );
        assert_eq!(parse("`x = 1`"), vec![span("x = 1", MONO)]);
    }

    #[test]
    fn nested_markers() {
        assert_eq!(
            parse("*a _b_ c*"),
            vec![
                span("a ", BOLD),
                span(
                    "b",
                    Style {
                        bold: true,
                        italic: true,
                        ..PLAIN
                    }
                ),
                span(" c", BOLD),
            ]
        );
    }

    #[test]
    fn markers_need_word_boundaries() {
        assert_eq!(
            parse("snake_case_name"),
            vec![span("snake_case_name", PLAIN)]
        );
        assert_eq!(parse("2*3*4"), vec![span("2*3*4", PLAIN)]);
        assert_eq!(parse("* não *"), vec![span("* não *", PLAIN)]);
        assert_eq!(parse("**"), vec![span("**", PLAIN)]);
        assert_eq!(parse("*aberto"), vec![span("*aberto", PLAIN)]);
        assert_eq!(
            parse("(*ok*)"),
            vec![span("(", PLAIN), span("ok", BOLD), span(")", PLAIN)]
        );
    }

    #[test]
    fn markers_do_not_cross_lines() {
        assert_eq!(parse("*um\ndois*"), vec![span("*um\ndois*", PLAIN)]);
    }

    #[test]
    fn code_block_is_literal_and_multiline() {
        assert_eq!(parse("```a *b*\nc```"), vec![span("a *b*\nc", MONO)]);
        assert_eq!(
            parse("veja `*x*` aqui"),
            vec![
                span("veja ", PLAIN),
                span("*x*", MONO),
                span(" aqui", PLAIN)
            ]
        );
    }

    #[test]
    fn links_are_detected_and_protected() {
        let spans = parse("abre https://ex.com/a_b_c.");
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[1].text, "https://ex.com/a_b_c");
        assert_eq!(spans[1].link.as_deref(), Some("https://ex.com/a_b_c"));
        assert_eq!(spans[2].text, ".");

        let spans = parse("site www.site.com.br, ok");
        assert_eq!(spans[1].link.as_deref(), Some("https://www.site.com.br"));

        let spans = parse("(ver https://x.com/a)");
        assert_eq!(spans[1].text, "https://x.com/a");
        assert_eq!(spans[2].text, ")");

        let spans = parse("https://pt.wikipedia.org/wiki/Rust_(linguagem)");
        assert_eq!(spans.len(), 1);
        assert!(spans[0].link.is_some());
    }

    #[test]
    fn bold_link() {
        let spans = parse("*https://x.com*");
        assert_eq!(spans.len(), 1);
        assert!(spans[0].style.bold);
        assert_eq!(spans[0].link.as_deref(), Some("https://x.com"));
    }

    #[test]
    fn not_a_link() {
        assert!(parse("email@www.com").iter().all(|s| s.link.is_none()));
        assert!(parse("http://").iter().all(|s| s.link.is_none()));
    }

    #[test]
    fn plain_text_roundtrip() {
        assert_eq!(plain(&parse("*a* _b_ c")), "a b c");
    }

    #[test]
    fn emoji_only() {
        assert!(is_emoji_only("😂"));
        assert!(is_emoji_only("👍🏽❤️"));
        assert!(is_emoji_only("👨‍👩‍👧"));
        assert!(is_emoji_only("🇧🇷🇵🇹"));
        assert!(!is_emoji_only("😂😂😂😂"));
        assert!(!is_emoji_only("oi 😂"));
        assert!(!is_emoji_only(""));
    }
}
