//! emberzap (app Tauri 2): backend do cliente WhatsApp para a interface React em `ui/`.
//!
//! - Protocolo em `emberzap-wa` (ou `emberzap-demo` com `--demo`), conversas no SQLite do
//!   `emberzap-store`, áudio no `emberzap-media`, integração com o Windows no `emberzap-desktop`.
//! - O backend avisa o que mudou (`events.rs` → `wa://event`); a interface relê pelos comandos
//!   (`commands.rs`), com o contrato em `ui/src/lib/types.ts` espelhado em `dto.rs`.
//! - Janela sem moldura com Mica (`window.rs`), bandeja (`tray.rs`), instância única (plugin,
//!   o primeiro registrado), notificações (`notify.rs` decide, `toast.rs` mostra) e saída limpa
//!   (`lifecycle.rs`: `Shutdown` e espera pelo backend antes do `exit`).

// Sem janela de console nem em debug: os logs vão para %LOCALAPPDATA%\emberzap\logs.
#![windows_subsystem = "windows"]

mod accounts;
mod app_icon;
mod assets;
mod audio;
mod calls;
mod channels;
mod chat_menu;
mod commands;
mod convert;
mod dto;
mod emoji_font;
mod events;
mod imports;
mod legacy;
mod lifecycle;
mod logging;
mod notify;
mod settings;
mod share;
mod shell_icon;
mod startup;
mod state;
mod status;
mod stickers;
mod storage;
mod thumbnails;
mod toast;
mod toast_avatar;
mod tray;
mod video_sticker;
mod window;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Context as _;
use emberzap_core::ChatStore;
use tauri::webview::PageLoadEvent;
use tauri::{Manager, RunEvent, WindowEvent};

use crate::assets::Assets;
use crate::audio::Audio;
use crate::state::{AppState, lock};

/// Nome mostrado ao usuário (janela, bandeja, notificações, aparelho conectado). Pastas de dados,
/// AUMID e nomes de arquivo continuam como "emberzap" para não perder sessão nem configurações.
pub(crate) const DISPLAY_NAME: &str = "EmberZap";

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Antes de tudo: a conta decide a pasta de dados (e com ela a dos logs).
    let profile = accounts::profile_arg(&args);
    emberzap_desktop::set_profile(profile.clone());
    // Antes do logger (que já grava na pasta de dados): pasta do nome antigo vira a nova.
    let migration = legacy::run(profile.is_none());
    logging::init();
    legacy::finish(migration);
    if let Some(id) = &profile {
        log::info!("conta extra {id}");
    }
    let demo = args.iter().any(|a| a == "--demo");

    let state = match build_state(demo) {
        Ok(state) => state,
        Err(e) => fatal(&format!("Não foi possível iniciar o EmberZap:\n{e:#}")),
    };
    *lock(&state.pending_open_chat) = lifecycle::open_chat_arg(&args);
    // `--minimized` vem da entrada de inicialização com o Windows (`startup.rs`).
    let start_hidden =
        state.settings().start_minimized || args.iter().any(|a| a == startup::MINIMIZED_ARG);

    let result = tauri::Builder::default()
        // Primeiro plugin, sempre: uma segunda execução entrega os argumentos para esta e sai.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // `emberzap --quit`: encerra a instância aberta pelo mesmo caminho do "Sair".
            if argv.iter().any(|a| a == "--quit") {
                log::info!("--quit recebido de outra execução");
                lifecycle::quit(app);
                return;
            }
            // A principal abre as contas extras com `--minimized` a cada início: a que já
            // estava aberta continua como está.
            if argv.iter().any(|a| a == startup::MINIMIZED_ARG) {
                return;
            }
            window::show_main(app);
            if let Some(jid) = lifecycle::open_chat_arg(&argv) {
                lifecycle::emit_open_chat(app, jid);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(navigation_guard())
        .manage(state)
        .manage(calls::CallsState::default())
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = handle.state::<AppState>();
            state.assets.install(&handle)?;

            let effect = window::reapply(&handle);
            log::info!("efeito da janela: {effect:?}");
            if let Err(e) = tray::setup(app) {
                log::warn!("sem ícone na bandeja: {e}");
            }
            // Depois da bandeja (que nasce com o ícone base) e antes de mostrar a janela.
            app_icon::apply(&handle);
            {
                let handle = handle.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    imports::clean_backgrounds(&handle.state::<AppState>());
                });
            }
            accounts::refresh_titles(&handle);
            if start_hidden {
                window::sync_webview(&handle);
            } else {
                window::show_main(&handle);
            }

            Audio::init_player(&handle);
            start_backend(&handle, &state);
            if !state.demo {
                std::thread::spawn(accounts::start_extras);
            }
            if emberzap_desktop::profile().is_none() {
                std::thread::spawn(shell_icon::clean_old_executables);
            }
            // O executável pode ter mudado de pasta ou de nome desde que a opção foi ligada:
            // a entrada de inicialização passa a apontar para este.
            if state.settings().launch_at_startup
                && let Err(e) = startup::set(true)
            {
                log::warn!("entrada de inicialização não atualizada: {e}");
            }
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            // Conversa pedida na linha de comando da primeira execução: entregue depois que a
            // interface teve tempo de assinar `app://open-chat`.
            let app = webview.app_handle().clone();
            let pending = lock(&app.state::<AppState>().pending_open_chat).take();
            if let Some(jid) = pending {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    lifecycle::emit_open_chat(&app, jid);
                });
            }
        })
        .on_window_event(|window, event| {
            let app = window.app_handle();
            let state = app.state::<AppState>();
            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    api.prevent_close();
                    if state.settings().close_to_tray && !state.quitting.load(Ordering::SeqCst) {
                        let _ = window.hide();
                        window::sync_webview(app);
                    } else {
                        lifecycle::quit(app);
                    }
                }
                WindowEvent::Focused(focused) => {
                    state.focused.store(*focused, Ordering::SeqCst);
                }
                // Minimizar e restaurar chegam como mudança de tamanho.
                WindowEvent::Resized(_) => window::sync_webview(app),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::launch_info,
            commands::get_connection,
            commands::get_account,
            commands::list_chats,
            commands::get_chat,
            commands::list_gallery,
            commands::delete_for_me,
            commands::mark_unread,
            commands::set_pinned,
            commands::set_archived,
            commands::set_muted,
            commands::delete_chat,
            commands::clear_chat,
            commands::set_chat_disappearing,
            commands::get_profile,
            commands::set_push_name,
            commands::set_about,
            commands::set_profile_picture,
            commands::remove_profile_picture,
            commands::get_privacy,
            commands::set_privacy,
            commands::set_default_disappearing,
            commands::get_blocklist,
            commands::block,
            commands::unblock,
            commands::list_audio_devices,
            commands::test_audio_output,
            commands::list_messages,
            commands::get_message,
            commands::list_contacts,
            commands::send_text,
            commands::send_media,
            commands::mark_read,
            commands::mark_played,
            commands::download_media,
            commands::react,
            commands::revoke,
            commands::edit_message,
            commands::pin_message,
            commands::list_pinned,
            commands::set_typing,
            commands::subscribe_presence,
            commands::fetch_avatar,
            commands::fetch_full_avatar,
            commands::request_pairing_code,
            commands::reconnect,
            commands::logout,
            commands::open_path,
            commands::save_file_as,
            commands::share_file,
            commands::open_url,
            commands::import_emoji_font,
            commands::reveal_path,
            commands::save_temp,
            commands::save_temp_raw,
            commands::import_background,
            commands::import_app_icon,
            commands::voice_start,
            commands::voice_stop,
            commands::voice_stop_keep,
            commands::audio_play,
            commands::audio_toggle,
            commands::audio_stop,
            commands::audio_seek,
            commands::audio_speed,
            commands::audio_state,
            commands::get_settings,
            commands::set_settings,
            commands::set_unread_badge,
            commands::set_active_chat,
            chat_menu::export_chat,
            chat_menu::report_chat,
            chat_menu::forward_messages,
            chat_menu::star_messages,
            chat_menu::list_starred,
            chat_menu::get_message_info,
            chat_menu::list_group_members,
            chat_menu::group_participants,
            chat_menu::list_chat_lists,
            chat_menu::create_chat_list,
            chat_menu::rename_chat_list,
            chat_menu::delete_chat_list,
            chat_menu::set_chat_in_list,
            logging::open_logs_folder,
            storage::media_storage,
            storage::tidy_media,
            storage::open_media_folder,
            stickers::list_picker_media,
            stickers::list_sticker_packs,
            stickers::send_picker_media,
            stickers::set_sticker_favorite,
            stickers::message_sticker_favorite,
            stickers::sticker_audio,
            stickers::picker_sticker_audio,
            stickers::prepare_sticker_sound,
            stickers::send_sound_sticker,
            stickers::create_sticker,
            stickers::create_video_sticker,
            status::list_statuses,
            status::list_saved_statuses,
            status::mark_status_viewed,
            status::post_text_status,
            status::post_media_status,
            status::delete_status,
            status::mute_status,
            status::save_status,
            status::reply_status,
            status::react_status,
            channels::channel_info,
            channels::search_channels,
            channels::recommended_channels,
            channels::follow_channel,
            channels::unfollow_channel,
            channels::channel_from_link,
            channels::create_channel,
            calls::list_calls,
            calls::active_call,
            calls::start_call,
            calls::accept_call,
            calls::reject_call,
            calls::end_call,
            calls::set_call_muted,
            calls::clear_call_log,
            accounts::add_account,
            accounts::remove_account,
            accounts::account_mode,
        ])
        .build(context(profile.as_deref()));

    let app = match result {
        Ok(app) => app,
        Err(e) => fatal(&format!("Erro ao iniciar o EmberZap:\n{e}")),
    };
    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            // Saída que não passou por `lifecycle::quit` (ex.: última janela fechada pelo
            // sistema): segura, encerra o backend e sai depois.
            if !app.state::<AppState>().quitting.load(Ordering::SeqCst) {
                api.prevent_exit();
                lifecycle::quit(app);
            }
        }
    });
}

/// Contexto do Tauri com o `identifier` da conta: cada conta tem o próprio mutex de instância
/// única e a própria pasta do WebView2 (`accounts.rs`).
fn context(profile: Option<&str>) -> tauri::Context<tauri::Wry> {
    let mut context = tauri::generate_context!();
    let config = context.config_mut();
    config.identifier = accounts::identifier(&config.identifier, profile);
    context
}

/// Pastas, store e configurações; nada aqui depende da janela.
fn build_state(demo: bool) -> anyhow::Result<AppState> {
    let data_dir = emberzap_desktop::data_dir()?;
    // A demonstração usa banco e pastas próprios para nunca misturar dados falsos com os reais.
    let store_path = data_dir.join(if demo { "demo.db" } else { "chats.db" });
    let store: Arc<dyn ChatStore> = Arc::new(
        emberzap_store::SqliteChatStore::open(&store_path)
            .with_context(|| format!("abrindo {}", store_path.display()))?,
    );
    let media_root = media_root(&data_dir, demo);
    let tmp_dir = data_dir.join("tmp");
    let assets = Assets::new(vec![
        media_root.join("media"),
        media_root.join("avatars"),
        tmp_dir.clone(),
        // Personalização (iguais na demonstração: o `settings.json` também é o mesmo).
        settings::backgrounds_dir(&data_dir),
        settings::icon_dir(&data_dir),
        settings::fonts_dir(&data_dir),
    ]);
    let settings = settings::load(&data_dir);
    // Fonte de emoji importada por uma versão que ainda não reduzia as grandes (o WebView
    // recusa > 30 MB): reduz no lugar uma vez, antes de a interface pedir a URL.
    if let Some(path) = settings.custom_emoji_font_path.as_deref() {
        imports::shrink_emoji_font_in_place(std::path::Path::new(path));
    }
    let auto_download = emberzap_wa::AutoDownload::new(settings::auto_download_policy(&settings));
    log::info!(
        "dados em {}{}",
        data_dir.display(),
        if demo { " (demonstração)" } else { "" }
    );
    Ok(AppState {
        demo,
        data_dir,
        tmp_dir,
        store,
        assets,
        commands: Mutex::new(None),
        backend_done: Mutex::new(None),
        connection: Mutex::new(dto::ConnectionState::Starting),
        account: Mutex::new(None),
        settings: Mutex::new(settings),
        effect: Mutex::new(dto::WindowEffect::None),
        active_chat: Mutex::new(None),
        focused: AtomicBool::new(false),
        unread_total: AtomicU32::new(0),
        waveforms: Mutex::new(Default::default()),
        audio: Audio::default(),
        quitting: AtomicBool::new(false),
        pending_open_chat: Mutex::new(None),
        pending_backgrounds: Mutex::new(Default::default()),
        applied_icon: Mutex::new(None),
        auto_download,
    })
}

/// Bloqueia navegações da janela para fora da interface. Com `dragDropEnabled: false` (o drop
/// de arquivos vai para o HTML), soltar um arquivo fora da área da conversa faria o WebView2
/// abrir o arquivo no lugar do app (`file:///...`); o mesmo vale para um link solto ou clicado
/// sem `target`. Só a própria interface (e o servidor do `cargo tauri dev`) pode carregar.
fn navigation_guard() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("navigation-guard")
        .on_navigation(|_webview, url| {
            let allowed = is_app_url(url);
            if !allowed {
                log::warn!("navegação bloqueada: {url}");
            }
            allowed
        })
        .build()
}

fn is_app_url(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" | "about" => true,
        "http" | "https" => match url.host_str() {
            Some("tauri.localhost") => true,
            Some("localhost") => tauri::is_dev(),
            _ => false,
        },
        _ => false,
    }
}

/// Onde o backend grava `media/` e `avatars/`.
fn media_root(data_dir: &std::path::Path, demo: bool) -> PathBuf {
    if demo {
        data_dir.join("demo")
    } else {
        data_dir.to_owned()
    }
}

fn start_backend(app: &tauri::AppHandle, state: &AppState) {
    let (sink, done) = events::sink(app);
    let store = Arc::clone(&state.store);
    let commands = if state.demo {
        Ok(emberzap_demo::spawn_in(
            store,
            sink,
            media_root(&state.data_dir, true),
        ))
    } else {
        emberzap_wa::spawn(
            emberzap_wa::WaConfig {
                data_dir: state.data_dir.clone(),
                device_name: DISPLAY_NAME.into(),
                // O mesmo `Arc`: `set_settings` troca as regras com o backend rodando.
                auto_download: state.auto_download.clone(),
            },
            store,
            sink,
        )
    };
    match commands {
        Ok(commands) => {
            *lock(&state.commands) = Some(commands);
            *lock(&state.backend_done) = Some(done);
            log::info!(
                "backend {} iniciado",
                if state.demo {
                    "de demonstração"
                } else {
                    "do WhatsApp"
                }
            );
        }
        Err(e) => {
            log::error!("backend não iniciou: {e:#}");
            let message = format!("{e:#}");
            *lock(&state.connection) = dto::ConnectionState::Offline {
                reason: message.clone(),
            };
        }
    }
}

/// Mostra o erro (caixa de mensagem no Windows, já que o app não tem console) e sai.
fn fatal(msg: &str) -> ! {
    log::error!("{msg}");
    eprintln!("{msg}");
    #[cfg(windows)]
    {
        let script = format!(
            "Add-Type -AssemblyName PresentationFramework; [System.Windows.MessageBox]::Show('{}', 'EmberZap') | Out-Null",
            msg.replace('\'', "''")
        );
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .status();
    }
    std::process::exit(1);
}
