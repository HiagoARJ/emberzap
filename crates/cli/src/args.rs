//! Definição da linha de comando.

use std::path::PathBuf;

use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use ferrozap_core::MediaKind;

const TEMPLATE: &str = "\
{before-help}{about-with-newline}
Uso: {usage}

{all-args}{after-help}";

const AFTER_HELP: &str = "\
Os dados ficam na mesma pasta do app gráfico (ou na indicada por --data-dir).
Os comandos só-leitura (chats, messages, export sem --media) apenas abrem o
banco local e podem rodar com o app aberto.

ATENÇÃO: não rode comandos que conectam (send, send-file, export --media,
listen, pair, logout) enquanto o app gráfico estiver aberto com a mesma
sessão; as duas conexões disputam o mesmo aparelho e uma derruba a outra.";

const CONNECTS: &str =
    "Este comando conecta ao WhatsApp: não o rode com o app gráfico aberto na mesma sessão.";

#[derive(Parser, Debug)]
#[command(
    name = "ferrozap-cli",
    version,
    about = "Linha de comando do ferrozap: lista, lê, envia, exporta e escuta conversas do WhatsApp.",
    help_template = TEMPLATE,
    after_help = AFTER_HELP,
    disable_help_flag = true,
    disable_version_flag = true,
    disable_help_subcommand = true,
    subcommand_help_heading = "Comandos",
    subcommand_value_name = "COMANDO",
    next_help_heading = "Opções"
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,

    #[command(subcommand)]
    pub command: CliCommand,

    #[arg(short = 'V', long, action = ArgAction::Version, help = "Mostra a versão")]
    version: Option<bool>,
}

#[derive(Args, Debug, Clone, Default)]
#[command(next_help_heading = "Opções globais")]
pub struct GlobalArgs {
    /// Saída em JSON, para scripts
    #[arg(long, global = true)]
    pub json: bool,

    /// Pasta de dados (padrão: a mesma do app gráfico)
    #[arg(long, global = true, value_name = "PASTA")]
    pub data_dir: Option<PathBuf>,

    /// Tempo máximo de espera em cada etapa da conexão/envio
    /// (padrão: 60 s; 300 s no pair)
    #[arg(long, global = true, value_name = "SEGUNDOS")]
    pub timeout: Option<u64>,

    /// Mostra logs do backend na saída de erro (-vv para mais detalhes)
    #[arg(short, long, global = true, action = ArgAction::Count)]
    pub verbose: u8,

    #[arg(short, long, global = true, action = ArgAction::Help, help = "Mostra esta ajuda")]
    help: Option<bool>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum CliCommand {
    /// Lista as conversas (não conecta)
    #[command(help_template = TEMPLATE, next_help_heading = "Opções")]
    Chats {
        /// Só conversas com mensagens não lidas
        #[arg(long)]
        unread: bool,
        /// Quantidade máxima de conversas
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
    },

    /// Mostra as mensagens de uma conversa (não conecta)
    #[command(help_template = TEMPLATE, next_help_heading = "Opções")]
    Messages {
        /// JID, número (5511...) ou parte do nome
        #[arg(value_name = "CONVERSA", help_heading = "Argumentos")]
        chat: String,
        /// Quantidade máxima de mensagens
        #[arg(long, value_name = "N", default_value_t = 50)]
        limit: usize,
        /// Só mensagens anteriores a esta (ID da mensagem)
        #[arg(long, value_name = "ID")]
        before: Option<String>,
    },

    /// Envia uma mensagem de texto e espera a confirmação do servidor
    #[command(help_template = TEMPLATE, next_help_heading = "Opções", after_help = CONNECTS)]
    Send {
        /// JID, número (5511...) ou parte do nome
        #[arg(value_name = "CONVERSA", help_heading = "Argumentos")]
        chat: String,
        /// Texto a enviar; "-" lê da entrada padrão
        #[arg(value_name = "TEXTO", help_heading = "Argumentos")]
        text: String,
        /// Responde a esta mensagem (ID)
        #[arg(long, value_name = "ID")]
        reply: Option<String>,
    },

    /// Envia um arquivo (foto, vídeo, áudio ou documento)
    #[command(help_template = TEMPLATE, next_help_heading = "Opções", after_help = CONNECTS)]
    SendFile {
        /// JID, número (5511...) ou parte do nome
        #[arg(value_name = "CONVERSA", help_heading = "Argumentos")]
        chat: String,
        /// Caminho do arquivo
        #[arg(value_name = "ARQUIVO", help_heading = "Argumentos")]
        file: PathBuf,
        /// Legenda
        #[arg(long, value_name = "TEXTO")]
        caption: Option<String>,
        /// Força o tipo: image, video, gif, audio, voice, document ou sticker
        /// (padrão: deduzido pela extensão)
        #[arg(long, value_enum, value_name = "TIPO", hide_possible_values = true)]
        kind: Option<MediaKindArg>,
    },

    /// Exporta uma conversa inteira (não conecta, exceto com --media)
    #[command(help_template = TEMPLATE, next_help_heading = "Opções")]
    Export {
        /// JID, número (5511...) ou parte do nome
        #[arg(value_name = "CONVERSA", help_heading = "Argumentos")]
        chat: String,
        /// Formato: txt (como o "Exportar conversa" do WhatsApp), json ou html
        #[arg(long, value_enum, value_name = "FORMATO", hide_possible_values = true)]
        format: ExportFormat,
        /// Arquivo de saída (padrão: saída padrão)
        #[arg(short, long, value_name = "ARQUIVO")]
        output: Option<PathBuf>,
        /// Baixa antes as mídias que faltam (conecta ao WhatsApp)
        #[arg(long)]
        media: bool,
    },

    /// Conecta e imprime cada mensagem nova como uma linha JSON, até Ctrl+C
    #[command(help_template = TEMPLATE, next_help_heading = "Opções", after_help = CONNECTS)]
    Listen {
        /// Só mensagens desta conversa
        #[arg(long, value_name = "CONVERSA")]
        chat: Option<String>,
    },

    /// Pareia este computador com o telefone (QR code ou código)
    #[command(help_template = TEMPLATE, next_help_heading = "Opções", after_help = CONNECTS)]
    Pair {
        /// Usa o código de pareamento para este número em vez do QR code
        #[arg(long, value_name = "NÚMERO")]
        phone: Option<String>,
        /// Inverte as cores do QR code (para terminais de fundo claro)
        #[arg(long)]
        invert: bool,
    },

    /// Desconecta este aparelho da conta do WhatsApp
    #[command(help_template = TEMPLATE, next_help_heading = "Opções", after_help = CONNECTS)]
    Logout,
}

impl CliCommand {
    /// Se o comando abre uma conexão com o WhatsApp.
    pub fn connects(&self) -> bool {
        match self {
            Self::Chats { .. } | Self::Messages { .. } => false,
            Self::Export { media, .. } => *media,
            Self::Send { .. }
            | Self::SendFile { .. }
            | Self::Listen { .. }
            | Self::Pair { .. }
            | Self::Logout => true,
        }
    }
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Txt,
    Json,
    Html,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKindArg {
    Image,
    Video,
    Gif,
    Audio,
    Voice,
    Document,
    Sticker,
}

impl From<MediaKindArg> for MediaKind {
    fn from(kind: MediaKindArg) -> Self {
        match kind {
            MediaKindArg::Image => Self::Image,
            MediaKindArg::Video => Self::Video,
            MediaKindArg::Gif => Self::Gif,
            MediaKindArg::Audio => Self::Audio,
            MediaKindArg::Voice => Self::Voice,
            MediaKindArg::Document => Self::Document,
            MediaKindArg::Sticker => Self::Sticker,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn help_warns_about_running_alongside_the_app() {
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("app gráfico estiver aberto"), "{help}");
        assert!(help.contains("Comandos"), "{help}");
    }

    #[test]
    fn parses_global_flags_after_subcommand() {
        let cli = Cli::try_parse_from(["ferrozap-cli", "chats", "--unread", "--json"]).unwrap();
        assert!(cli.global.json);
        assert!(matches!(
            cli.command,
            CliCommand::Chats {
                unread: true,
                limit: None
            }
        ));
    }
}
