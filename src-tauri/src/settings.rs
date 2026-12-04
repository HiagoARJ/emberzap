//! `data_dir/settings.json`, e a validação do que a interface manda gravar.
//!
//! Fundos e ícone personalizado só podem apontar para arquivos que o próprio app importou
//! (`data_dir/backgrounds` e `data_dir/icon`): a interface nunca consegue fazer o backend
//! servir (protocolo de assets) ou ler um arquivo arbitrário pelo `settings.json`.

use std::path::{Component, Path, PathBuf};

use anyhow::Context as _;

use crate::dto::{ChatBackground, Settings};

const FILE: &str = "settings.json";

pub fn path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE)
}

/// Imagens de fundo importadas (`import_background`).
pub fn backgrounds_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backgrounds")
}

/// Ícone personalizado (`import_app_icon`).
pub fn icon_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("icon")
}

/// Fonte de emoji personalizada (`import_emoji_font`).
pub fn fonts_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("fonts")
}

/// Arquivo ausente ou inválido: padrões (o inválido é só registrado no log; o próximo
/// `save` o substitui). Fundos com valores fora dos limites voltam ao padrão um a um.
pub fn load(data_dir: &Path) -> Settings {
    let path = path(data_dir);
    let mut settings = match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|err| {
            log::warn!("{} inválido, usando os padrões: {err}", path.display());
            Settings::default()
        }),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(err) => {
            log::warn!("não deu para ler {}: {err}", path.display());
            Settings::default()
        }
    };
    sanitize(&mut settings, data_dir);
    settings
}

/// Grava num arquivo temporário e renomeia, para um desligamento no meio não deixar
/// o JSON pela metade. As URLs (`imageUrl`) não vão para o disco: são refeitas na leitura.
pub fn save(data_dir: &Path, settings: &Settings) -> anyhow::Result<()> {
    let path = path(data_dir);
    let tmp = path.with_extension("json.tmp");
    let mut settings = settings.clone();
    clear_urls(&mut settings);
    let json = serde_json::to_vec_pretty(&settings)?;
    std::fs::write(&tmp, json).with_context(|| format!("gravando {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("renomeando para {}", path.display()))?;
    Ok(())
}

pub fn clear_urls(settings: &mut Settings) {
    for background in settings.backgrounds_mut() {
        background.image_url = None;
    }
    settings.custom_emoji_font_url = None;
}

/// Confere o que a interface mandou em `set_settings`; o erro (pt-BR) vai para a interface.
pub fn validate(settings: &Settings, data_dir: &Path) -> Result<(), String> {
    validate_background(&settings.chat_background_dark, data_dir)
        .map_err(|e| format!("Fundo padrão do tema escuro: {e}"))?;
    validate_background(&settings.chat_background_light, data_dir)
        .map_err(|e| format!("Fundo padrão do tema claro: {e}"))?;
    for (jid, background) in &settings.chat_background_overrides {
        validate_background(background, data_dir)
            .map_err(|e| format!("Fundo da conversa {jid}: {e}"))?;
    }
    validate_favorites(&settings.favorite_chats)?;
    for device in [&settings.input_device, &settings.output_device]
        .into_iter()
        .flatten()
    {
        if device.is_empty() || device.len() > MAX_DEVICE_ID {
            return Err("Dispositivo de áudio inválido.".into());
        }
    }
    validate_auto_download(settings)?;
    validate_emoji_font(settings, data_dir)?;
    validate_icon(settings, data_dir)
}

fn validate_emoji_font(settings: &Settings, data_dir: &Path) -> Result<(), String> {
    match &settings.custom_emoji_font_path {
        Some(path) if !is_inside(Path::new(path), &fonts_dir(data_dir)) => Err(
            "Fonte de emoji inválida: escolha o arquivo pelo EmberZap para ele ser importado."
                .into(),
        ),
        _ => Ok(()),
    }
}

/// Teto de conversas com regra própria de download automático.
pub const MAX_AUTO_DOWNLOAD_OVERRIDES: usize = 1000;

fn validate_auto_download(settings: &Settings) -> Result<(), String> {
    let max = emberzap_wa::MAX_SIZE_MB;
    if settings.auto_download.max_size_mb > max {
        return Err(format!(
            "Limite do download automático fora do intervalo 0–{max} MB."
        ));
    }
    if settings.community_media_ttl_minutes > crate::dto::MAX_COMMUNITY_MEDIA_TTL_MINUTES {
        return Err("Prazo da mídia de comunidades fora do intervalo (até 7 dias).".into());
    }
    if settings.auto_download_overrides.len() > MAX_AUTO_DOWNLOAD_OVERRIDES {
        return Err(format!(
            "Conversas demais com download automático próprio (máximo \
             {MAX_AUTO_DOWNLOAD_OVERRIDES})."
        ));
    }
    for (jid, rules) in &settings.auto_download_overrides {
        if !is_chat_jid(jid) {
            return Err(format!("Conversa inválida no download automático: {jid}"));
        }
        if rules.max_size_mb > max {
            return Err(format!(
                "Limite do download automático da conversa {jid} fora do intervalo 0–{max} MB."
            ));
        }
    }
    Ok(())
}

/// Regras do download automático no formato do backend do WhatsApp.
pub fn auto_download_policy(settings: &Settings) -> emberzap_wa::AutoDownloadPolicy {
    let rules = |r: &crate::dto::AutoDownloadRules| emberzap_wa::AutoDownloadRules {
        image: r.image,
        audio: r.audio,
        voice: r.voice,
        video: r.video,
        gif: r.gif,
        document: r.document,
        sticker: r.sticker,
        max_size_mb: r.max_size_mb.min(emberzap_wa::MAX_SIZE_MB),
    };
    emberzap_wa::AutoDownloadPolicy {
        enabled: settings.auto_download_enabled,
        default: rules(&settings.auto_download),
        overrides: settings
            .auto_download_overrides
            .iter()
            .map(|(jid, r)| (jid.clone(), rules(r)))
            .collect(),
        community_ttl_minutes: settings.community_media_ttl_minutes,
    }
}

/// Teto das favoritas: bem acima do uso real, só para um `settings.json` não crescer sem fim.
pub const MAX_FAVORITES: usize = 500;
const MAX_DEVICE_ID: usize = 512;

/// `usuário@servidor` de conversa (sem dispositivo), nos servidores que o app conhece.
pub fn is_chat_jid(jid: &str) -> bool {
    let Some((user, server)) = jid.split_once('@') else {
        return false;
    };
    matches!(
        server,
        "s.whatsapp.net" | "g.us" | "lid" | "newsletter" | "broadcast"
    ) && !user.is_empty()
        && user.len() <= 64
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn validate_favorites(favorites: &[String]) -> Result<(), String> {
    if favorites.len() > MAX_FAVORITES {
        return Err(format!("Favoritas demais (máximo {MAX_FAVORITES})."));
    }
    let mut seen = std::collections::HashSet::new();
    for jid in favorites {
        if !is_chat_jid(jid) {
            return Err(format!("Conversa favorita inválida: {jid}"));
        }
        if !seen.insert(jid.as_str()) {
            return Err(format!("Conversa favorita repetida: {jid}"));
        }
    }
    Ok(())
}

fn validate_icon(settings: &Settings, data_dir: &Path) -> Result<(), String> {
    match &settings.custom_icon_path {
        Some(path) if !is_inside(Path::new(path), &icon_dir(data_dir)) => Err(
            "Ícone personalizado inválido: escolha a imagem pelo EmberZap para ela ser importada."
                .into(),
        ),
        _ => Ok(()),
    }
}

fn validate_background(background: &ChatBackground, data_dir: &Path) -> Result<(), String> {
    for color in [&background.color, &background.color2]
        .into_iter()
        .flatten()
    {
        if !is_hex_color(color) {
            return Err(format!("cor inválida \"{color}\" (use o formato #rrggbb)."));
        }
    }
    check_range("escurecimento", background.dim, 80.0)?;
    check_range("desfoque", background.blur, 20.0)?;
    check_range("ângulo do degradê", background.angle, 360.0)?;
    if let Some(path) = &background.image_path
        && !is_inside(Path::new(path), &backgrounds_dir(data_dir))
    {
        return Err(
            "imagem inválida: escolha a imagem pelo EmberZap para ela ser importada.".into(),
        );
    }
    Ok(())
}

fn check_range(name: &str, value: f64, max: f64) -> Result<(), String> {
    if value.is_finite() && (0.0..=max).contains(&value) {
        Ok(())
    } else {
        Err(format!("{name} fora do intervalo 0–{max}: {value}."))
    }
}

/// `#rrggbb`, só isso (sem `#rgb`, nomes ou `rgb()`): a interface monta o CSS com ele.
fn is_hex_color(text: &str) -> bool {
    text.strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Arquivo diretamente dentro de `dir`: caminho absoluto, sem `.`/`..` e sem subpastas.
/// A comparação é só léxica (o arquivo pode nem existir ainda) e, no Windows, sem caixa.
pub fn is_inside(path: &Path, dir: &Path) -> bool {
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return false;
    }
    let (Some(parent), Some(_)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let normalize = |p: &Path| -> Vec<String> {
        p.components()
            .map(|c| {
                let text = c.as_os_str().to_string_lossy();
                if cfg!(windows) {
                    text.to_lowercase()
                } else {
                    text.into_owned()
                }
            })
            .collect()
    };
    normalize(parent) == normalize(dir)
}

/// Arquivo gravado por outra versão (ou editado à mão): o que não passa na validação volta ao
/// padrão, com aviso, em vez de derrubar o arquivo inteiro.
fn sanitize(settings: &mut Settings, data_dir: &Path) {
    clear_urls(settings);
    for (label, background) in [
        ("escuro", &mut settings.chat_background_dark),
        ("claro", &mut settings.chat_background_light),
    ] {
        if let Err(e) = validate_background(background, data_dir) {
            log::warn!(
                "fundo padrão do tema {label} inválido no settings.json, usando o padrão: {e}"
            );
            *background = ChatBackground::default();
        }
    }
    settings
        .chat_background_overrides
        .retain(
            |jid, background| match validate_background(background, data_dir) {
                Ok(()) => true,
                Err(e) => {
                    log::warn!(
                        "fundo da conversa {jid} inválido no settings.json, descartado: {e}"
                    );
                    false
                }
            },
        );
    if let Err(e) = validate_icon(settings, data_dir) {
        log::warn!("{e} (settings.json)");
        settings.custom_icon_path = None;
    }
    if let Err(e) = validate_emoji_font(settings, data_dir) {
        log::warn!("{e} (settings.json)");
        settings.custom_emoji_font_path = None;
    }
    // Favoritas inválidas ou repetidas saem uma a uma, mantendo a ordem das demais.
    let mut seen = std::collections::HashSet::new();
    settings
        .favorite_chats
        .retain(|jid| is_chat_jid(jid) && seen.insert(jid.clone()));
    settings.favorite_chats.truncate(MAX_FAVORITES);
    // Download automático: limite fora do intervalo volta ao teto; exceções inválidas saem.
    let max = emberzap_wa::MAX_SIZE_MB;
    settings.auto_download.max_size_mb = settings.auto_download.max_size_mb.min(max);
    settings.community_media_ttl_minutes = settings
        .community_media_ttl_minutes
        .min(crate::dto::MAX_COMMUNITY_MEDIA_TTL_MINUTES);
    settings
        .auto_download_overrides
        .retain(|jid, rules| is_chat_jid(jid) && rules.max_size_mb <= max);
    while settings.auto_download_overrides.len() > MAX_AUTO_DOWNLOAD_OVERRIDES {
        settings.auto_download_overrides.pop_last();
    }
    for device in [&mut settings.input_device, &mut settings.output_device] {
        if device
            .as_ref()
            .is_some_and(|d| d.is_empty() || d.len() > MAX_DEVICE_ID)
        {
            *device = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::{AppIconId, ChatBackgroundKind, ThemeMode};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("emberzap-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn roundtrip_and_defaults() {
        let dir = temp_dir("settings");
        assert_eq!(load(&dir), Settings::default());
        let custom = Settings {
            theme: ThemeMode::Light,
            close_to_tray: false,
            ..Settings::default()
        };
        save(&dir, &custom).unwrap();
        assert_eq!(load(&dir), custom);
        std::fs::write(path(&dir), b"{ quebrado").unwrap();
        assert_eq!(load(&dir), Settings::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// O `settings.json` da versão anterior (sem fundo nem ícone) carrega com os padrões novos.
    #[test]
    fn old_settings_file_loads() {
        let dir = temp_dir("settings-old");
        std::fs::write(
            path(&dir),
            br#"{ "theme": "dark", "effect": "none", "notifications": false,
                  "notificationPreview": true, "closeToTray": true, "startMinimized": false,
                  "enterToSend": true }"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert!(!loaded.notifications);
        assert_eq!(loaded.chat_background_dark, ChatBackground::default());
        assert_eq!(loaded.chat_background_light, ChatBackground::default());
        assert!(loaded.chat_background_overrides.is_empty());
        assert_eq!(loaded.app_icon, AppIconId::Default);
        assert_eq!(loaded.custom_icon_path, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn urls_are_not_saved_and_bad_values_are_dropped_on_load() {
        let dir = temp_dir("settings-sanitize");
        let image = backgrounds_dir(&dir).join("abc.jpg");
        let settings = Settings {
            chat_background_dark: ChatBackground {
                kind: ChatBackgroundKind::Image,
                image_path: Some(image.to_string_lossy().into_owned()),
                image_url: Some("http://asset.localhost/x".into()),
                ..ChatBackground::default()
            },
            ..Settings::default()
        };
        save(&dir, &settings).unwrap();
        let text = std::fs::read_to_string(path(&dir)).unwrap();
        assert!(!text.contains("asset.localhost"), "{text}");
        let loaded = load(&dir);
        assert_eq!(
            loaded.chat_background_dark.image_path.as_deref(),
            Some(image.to_string_lossy().as_ref())
        );
        assert_eq!(loaded.chat_background_dark.image_url, None);

        // Editado à mão: caminho fora da pasta e cor inválida.
        std::fs::write(
            path(&dir),
            br##"{ "chatBackgroundLight": { "kind": "image", "imagePath": "C:\\Windows\\win.ini" },
                   "chatBackgroundOverrides": { "a": { "color": "red" }, "b": { "color": "#00ff00" } },
                   "appIcon": "custom", "customIconPath": "C:\\x\\custom.png" }"##,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.chat_background_light, ChatBackground::default());
        assert_eq!(
            loaded.chat_background_overrides.keys().collect::<Vec<_>>(),
            ["b"]
        );
        assert_eq!(loaded.custom_icon_path, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn validation() {
        let data = if cfg!(windows) {
            PathBuf::from(r"C:\Users\a\AppData\Local\emberzap")
        } else {
            PathBuf::from("/home/a/.local/share/emberzap")
        };
        let ok = |s: &Settings| validate(s, &data);
        let with = |f: &dyn Fn(&mut ChatBackground)| {
            let mut s = Settings::default();
            f(&mut s.chat_background_dark);
            s
        };
        assert_eq!(ok(&Settings::default()), Ok(()));
        let good = with(&|b| {
            b.kind = ChatBackgroundKind::Gradient;
            b.color = Some("#0a1B2c".into());
            b.color2 = Some("#FFFFFF".into());
            b.angle = 360.0;
            b.dim = 80.0;
            b.blur = 20.0;
            b.image_path = Some(
                backgrounds_dir(&data)
                    .join("f00.jpg")
                    .to_string_lossy()
                    .into(),
            );
        });
        assert_eq!(ok(&good), Ok(()));

        for bad in [
            with(&|b| b.color = Some("#fff".into())),
            with(&|b| b.color = Some("red".into())),
            with(&|b| b.color2 = Some("#12345g".into())),
            with(&|b| b.dim = 81.0),
            with(&|b| b.dim = -1.0),
            with(&|b| b.blur = 20.5),
            with(&|b| b.angle = 361.0),
            with(&|b| b.angle = f64::NAN),
            with(&|b| b.image_path = Some(data.join("chats.db").to_string_lossy().into())),
            with(&|b| {
                b.image_path = Some(
                    backgrounds_dir(&data)
                        .join("..")
                        .join("chats.db")
                        .to_string_lossy()
                        .into(),
                );
            }),
            with(&|b| b.image_path = Some("abc.jpg".into())),
        ] {
            let error = ok(&bad).expect_err("deveria rejeitar");
            assert!(error.starts_with("Fundo padrão do tema escuro:"), "{error}");
        }

        let mut override_bad = Settings::default();
        override_bad.chat_background_overrides.insert(
            "x@s.whatsapp.net".into(),
            with(&|b| b.blur = 99.0).chat_background_dark,
        );
        assert!(ok(&override_bad).unwrap_err().contains("x@s.whatsapp.net"));

        let icon = |p: PathBuf| Settings {
            app_icon: AppIconId::Custom,
            custom_icon_path: Some(p.to_string_lossy().into()),
            ..Settings::default()
        };
        assert_eq!(ok(&icon(icon_dir(&data).join("custom.png"))), Ok(()));
        assert!(ok(&icon(backgrounds_dir(&data).join("custom.png"))).is_err());
        assert!(ok(&icon(icon_dir(&data).join("sub").join("custom.png"))).is_err());
    }

    #[test]
    fn favorites_are_validated_and_sanitized() {
        let data = std::env::temp_dir();
        let with = |favorites: &[&str]| Settings {
            favorite_chats: favorites.iter().map(|s| (*s).to_owned()).collect(),
            ..Settings::default()
        };
        assert_eq!(
            validate(
                &with(&["5511@s.whatsapp.net", "1203-16@g.us", "99@lid"]),
                &data
            ),
            Ok(())
        );
        for bad in [
            with(&["semarroba"]),
            with(&["5511:2@s.whatsapp.net"]),
            with(&["5511@exemplo.com"]),
            with(&["@g.us"]),
            with(&["a@g.us", "a@g.us"]),
        ] {
            assert!(validate(&bad, &data).is_err(), "{:?}", bad.favorite_chats);
        }
        let many: Vec<String> = (0..=MAX_FAVORITES)
            .map(|i| format!("{i}@s.whatsapp.net"))
            .collect();
        let too_many = Settings {
            favorite_chats: many,
            ..Settings::default()
        };
        assert!(validate(&too_many, &data).is_err());

        let dir = temp_dir("settings-favorites");
        std::fs::write(
            path(&dir),
            br#"{ "favoriteChats": ["b@g.us", "lixo", "a@s.whatsapp.net", "b@g.us"],
                  "inputDevice": "" }"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.favorite_chats, ["b@g.us", "a@s.whatsapp.net"]);
        assert_eq!(loaded.input_device, None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn auto_download_is_validated_sanitized_and_converted() {
        use crate::dto::AutoDownloadRules;
        let data = std::env::temp_dir();
        let mut ok = Settings::default();
        ok.auto_download.max_size_mb = 2048;
        ok.auto_download_overrides.insert(
            "status@broadcast".into(),
            AutoDownloadRules {
                video: true,
                max_size_mb: 0,
                ..AutoDownloadRules::default()
            },
        );
        assert_eq!(validate(&ok, &data), Ok(()));

        let mut too_big = Settings::default();
        too_big.auto_download.max_size_mb = 2049;
        assert!(validate(&too_big, &data).is_err());
        let mut bad_jid = Settings::default();
        bad_jid
            .auto_download_overrides
            .insert("lixo".into(), AutoDownloadRules::default());
        assert!(validate(&bad_jid, &data).unwrap_err().contains("lixo"));
        let mut bad_override = Settings::default();
        bad_override.auto_download_overrides.insert(
            "1@g.us".into(),
            AutoDownloadRules {
                max_size_mb: 5000,
                ..AutoDownloadRules::default()
            },
        );
        assert!(validate(&bad_override, &data).is_err());
        let mut many = Settings::default();
        for i in 0..=MAX_AUTO_DOWNLOAD_OVERRIDES {
            many.auto_download_overrides
                .insert(format!("{i}@s.whatsapp.net"), AutoDownloadRules::default());
        }
        assert!(validate(&many, &data).is_err());

        // Política do backend: chave geral, padrão e exceções.
        let policy = auto_download_policy(&ok);
        assert!(policy.enabled);
        assert_eq!(policy.default.max_size_mb, 2048);
        assert!(policy.overrides["status@broadcast"].video);
        assert!(!auto_download_policy(&Settings::default()).default.video);

        // Arquivo antigo (sem os campos) e arquivo editado à mão.
        let dir = temp_dir("settings-autodownload");
        std::fs::write(path(&dir), br#"{ "theme": "dark" }"#).unwrap();
        let loaded = load(&dir);
        assert!(loaded.auto_download_enabled);
        assert_eq!(loaded.auto_download, AutoDownloadRules::default());
        assert!(loaded.auto_download_overrides.is_empty());
        std::fs::write(
            path(&dir),
            br#"{ "autoDownloadEnabled": false, "autoDownload": { "maxSizeMb": 99999 },
                  "autoDownloadOverrides": { "x": {}, "1@g.us": { "document": true } } }"#,
        )
        .unwrap();
        let loaded = load(&dir);
        assert!(!loaded.auto_download_enabled);
        assert_eq!(loaded.auto_download.max_size_mb, 2048);
        assert_eq!(
            loaded.auto_download_overrides.keys().collect::<Vec<_>>(),
            ["1@g.us"]
        );
        assert!(loaded.auto_download_overrides["1@g.us"].document);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(windows)]
    #[test]
    fn inside_ignores_case_and_separators_on_windows() {
        let dir = Path::new(r"C:\Data\backgrounds");
        assert!(is_inside(Path::new(r"c:\data\BACKGROUNDS\a.jpg"), dir));
        assert!(is_inside(Path::new("C:/Data/backgrounds/a.jpg"), dir));
        assert!(!is_inside(
            Path::new(r"C:\Data\backgrounds"),
            Path::new(r"C:\Data\backgrounds")
        ));
        assert!(!is_inside(Path::new(r"C:\Data\backgroundsx\a.jpg"), dir));
    }
}
