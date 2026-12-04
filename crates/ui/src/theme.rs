//! Paleta e medidas compartilhadas pelas telas.

use egui::Color32;

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// Fundo da janela e da lista de conversas.
    pub panel: Color32,
    /// Fundo da área de mensagens.
    pub chat_background: Color32,
    /// Cabeçalhos, compositor e campos de texto.
    pub surface: Color32,
    pub surface_hover: Color32,
    pub surface_selected: Color32,
    pub divider: Color32,
    pub bubble_in: Color32,
    pub bubble_out: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    /// Texto ou ícone sobre `accent`.
    pub on_accent: Color32,
    pub link: Color32,
    /// Tique duplo de mensagem lida.
    pub read_tick: Color32,
    pub danger: Color32,
    pub bubble_rounding: u8,
    pub bubble_max_width: f32,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            dark: true,
            panel: Color32::from_rgb(0x11, 0x1b, 0x21),
            chat_background: Color32::from_rgb(0x0b, 0x14, 0x1a),
            surface: Color32::from_rgb(0x20, 0x2c, 0x33),
            surface_hover: Color32::from_rgb(0x2a, 0x39, 0x42),
            surface_selected: Color32::from_rgb(0x2a, 0x39, 0x42),
            divider: Color32::from_rgb(0x22, 0x2d, 0x34),
            bubble_in: Color32::from_rgb(0x20, 0x2c, 0x33),
            bubble_out: Color32::from_rgb(0x00, 0x5c, 0x4b),
            text: Color32::from_rgb(0xe9, 0xed, 0xef),
            text_muted: Color32::from_rgb(0x86, 0x96, 0xa0),
            accent: Color32::from_rgb(0x00, 0xa8, 0x84),
            on_accent: Color32::from_rgb(0x11, 0x1b, 0x21),
            link: Color32::from_rgb(0x53, 0xbd, 0xeb),
            read_tick: Color32::from_rgb(0x53, 0xbd, 0xeb),
            danger: Color32::from_rgb(0xf1, 0x5c, 0x6d),
            bubble_rounding: 8,
            bubble_max_width: 520.0,
        }
    }

    pub fn light() -> Self {
        Self {
            dark: false,
            panel: Color32::from_rgb(0xff, 0xff, 0xff),
            chat_background: Color32::from_rgb(0xef, 0xea, 0xe2),
            surface: Color32::from_rgb(0xf0, 0xf2, 0xf5),
            surface_hover: Color32::from_rgb(0xf5, 0xf6, 0xf6),
            surface_selected: Color32::from_rgb(0xe9, 0xed, 0xef),
            divider: Color32::from_rgb(0xe9, 0xed, 0xef),
            bubble_in: Color32::from_rgb(0xff, 0xff, 0xff),
            bubble_out: Color32::from_rgb(0xd9, 0xfd, 0xd3),
            text: Color32::from_rgb(0x11, 0x1b, 0x21),
            text_muted: Color32::from_rgb(0x66, 0x77, 0x81),
            accent: Color32::from_rgb(0x00, 0xa8, 0x84),
            on_accent: Color32::from_rgb(0xff, 0xff, 0xff),
            link: Color32::from_rgb(0x02, 0x7e, 0xb5),
            read_tick: Color32::from_rgb(0x53, 0xbd, 0xeb),
            danger: Color32::from_rgb(0xea, 0x00, 0x38),
            bubble_rounding: 8,
            bubble_max_width: 520.0,
        }
    }
}
