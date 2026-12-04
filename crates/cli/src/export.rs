//! Exportação de uma conversa em texto (formato do WhatsApp), JSON e HTML: a lógica é a
//! de `ferrozap-export`, a mesma que o app usa no "Exportar conversa".

pub use ferrozap_export::{Export, escape_html, load_all_messages, to_html, to_json, to_txt};
