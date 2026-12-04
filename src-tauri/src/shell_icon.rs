//! Ícone escolhido em Personalização fora da própria janela: botão da barra de tarefas e
//! Explorer.
//!
//! - Barra de tarefas: o Windows 11 agrupa os botões pelo programa e mostra o ícone do `.exe`,
//!   ignorando o `WM_SETICON` da janela. Como o Chrome faz com os perfis, a janela ganha um
//!   AUMID próprio e `RelaunchIconResource` apontando para um `.ico` gerado do ícone escolhido
//!   (`data_dir/icon/app-<hash>.ico`, nome novo a cada ícone para o cache do Windows não
//!   segurar o antigo). Fixar o botão também leva esse ícone.
//! - Explorer: mostra o ícone gravado no `.exe`. A conta principal regrava o grupo de ícones
//!   numa cópia do executável e troca os arquivos (o em uso é só renomeado, como numa
//!   atualização; o processo aberto continua rodando dele). `icon/exe-icon.txt` guarda para
//!   qual executável (tamanho + data) e ícone isso já foi feito, para não refazer a cada início
//!   e para refazer quando um executável novo for copiado por cima.
//! - O ícone "Padrão" é o `icons/icon.ico` da compilação: escolhê-lo devolve o original.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use image::RgbaImage;
use image::imageops::FilterType;
use tauri::AppHandle;

/// O ícone com que o `.exe` é compilado (o "Padrão").
const DEFAULT_ICO: &[u8] = include_bytes!("../icons/icon.ico");
/// Tamanhos do `.ico` gerado: o Explorer e a barra pedem de 16 a 256 conforme a escala.
const ICO_SIZES: [u32; 7] = [16, 20, 24, 32, 48, 64, 256];
const MARKER: &str = "exe-icon.txt";
/// Sufixo do executável trocado (apagado na próxima abertura).
const OLD_SUFFIX: &str = ".icon-old";

/// Uma imagem de um `.ico` (o mesmo formato vai para o recurso `RT_ICON` do executável).
#[derive(Clone, Debug, PartialEq)]
struct IcoEntry {
    width: u8,
    height: u8,
    colors: u8,
    planes: u16,
    bit_count: u16,
    data: Vec<u8>,
}

/// `.ico` com PNGs em vários tamanhos, a partir do ícone de 256 (e do de 32 já ajustado).
fn encode_ico(big: &RgbaImage, small: &RgbaImage) -> anyhow::Result<Vec<u8>> {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    let mut frames = Vec::with_capacity(ICO_SIZES.len());
    for size in ICO_SIZES {
        let image = if size == small.width() {
            small.clone()
        } else if size == big.width() {
            big.clone()
        } else {
            image::imageops::resize(big, size, size, FilterType::Lanczos3)
        };
        frames.push(IcoFrame::as_png(
            image.as_raw(),
            size,
            size,
            image::ExtendedColorType::Rgba8,
        )?);
    }
    let mut out = Vec::new();
    IcoEncoder::new(&mut out).encode_images(&frames)?;
    Ok(out)
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Lê um `.ico` (cabeçalho de 6 bytes + entradas de 16 com o deslocamento de cada imagem).
fn parse_ico(bytes: &[u8]) -> Option<Vec<IcoEntry>> {
    if u16_at(bytes, 0)? != 0 || u16_at(bytes, 2)? != 1 {
        return None;
    }
    let count = usize::from(u16_at(bytes, 4)?);
    (0..count)
        .map(|i| {
            let at = 6 + i * 16;
            let size = u32_at(bytes, at + 8)? as usize;
            let offset = u32_at(bytes, at + 12)? as usize;
            Some(IcoEntry {
                width: *bytes.get(at)?,
                height: *bytes.get(at + 1)?,
                colors: *bytes.get(at + 2)?,
                planes: u16_at(bytes, at + 4)?,
                bit_count: u16_at(bytes, at + 6)?,
                data: bytes.get(offset..offset.checked_add(size)?)?.to_vec(),
            })
        })
        .collect()
}

/// `GRPICONDIR` do recurso `RT_GROUP_ICON`: como o cabeçalho do `.ico`, mas cada entrada tem
/// 14 bytes e leva o id do `RT_ICON` no lugar do deslocamento.
fn group_data(entries: &[IcoEntry], ids: &[u16]) -> Vec<u8> {
    let mut out = Vec::with_capacity(6 + entries.len() * 14);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (entry, id) in entries.iter().zip(ids) {
        out.extend_from_slice(&[entry.width, entry.height, entry.colors, 0]);
        out.extend_from_slice(&entry.planes.to_le_bytes());
        out.extend_from_slice(&entry.bit_count.to_le_bytes());
        out.extend_from_slice(&(entry.data.len() as u32).to_le_bytes());
        out.extend_from_slice(&id.to_le_bytes());
    }
    out
}

/// Ids dos `RT_ICON` que um `GRPICONDIR` referencia.
fn group_ids(group: &[u8]) -> Vec<u16> {
    let count = u16_at(group, 4).map_or(0, usize::from);
    (0..count)
        .filter_map(|i| u16_at(group, 6 + i * 14 + 12))
        .collect()
}

/// FNV-1a: nome de arquivo e marca estáveis para o mesmo conteúdo.
fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Bytes do `.ico` do ícone escolhido: `None` em `icons` = o "Padrão" da compilação.
pub fn ico_bytes(icons: Option<(&RgbaImage, &RgbaImage)>) -> Vec<u8> {
    match icons {
        Some((big, small)) => encode_ico(big, small).unwrap_or_else(|e| {
            log::warn!("ícone .ico não gerado, usando o padrão: {e:#}");
            DEFAULT_ICO.to_vec()
        }),
        None => DEFAULT_ICO.to_vec(),
    }
}

/// Grava `dir/app-<hash>.ico` (se ainda não existe) e devolve o caminho.
fn write_ico(dir: &Path, ico: &[u8]) -> anyhow::Result<PathBuf> {
    std::fs::create_dir_all(dir).with_context(|| format!("criando {}", dir.display()))?;
    let path = dir.join(format!("app-{:016x}.ico", hash(ico)));
    if std::fs::read(&path).ok().as_deref() != Some(ico) {
        std::fs::write(&path, ico).with_context(|| format!("gravando {}", path.display()))?;
    }
    Ok(path)
}

/// AUMID do botão da barra: um por conta, para cada janela mostrar o ícone da sua conta.
fn window_aumid() -> String {
    match emberzap_desktop::profile() {
        Some(id) => format!("EmberZap.App.{id}"),
        None => "EmberZap.App".to_owned(),
    }
}

/// Aplica o ícone escolhido fora da janela: botão da barra (todas as contas) e o `.exe` (só a
/// principal, que é a dona do executável). Roda numa thread; nada aqui trava a interface.
pub fn apply(app: &AppHandle, ico: Vec<u8>, is_default: bool) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = tauri::Manager::state::<crate::state::AppState>(&app);
        let dir = crate::settings::icon_dir(&state.data_dir);
        match write_ico(&dir, &ico) {
            Ok(path) => platform::set_taskbar_icon(&app, &path),
            Err(e) => log::warn!("ícone da barra de tarefas não gerado: {e:#}"),
        }
        if emberzap_desktop::profile().is_none()
            && let Err(e) = platform::sync_exe_icon(&dir, &ico, is_default)
        {
            log::warn!("ícone do executável não trocado: {e:#}");
        }
    });
}

/// Apaga executáveis trocados por `sync_exe_icon` em execuções anteriores (o que ainda estiver
/// em uso fica para a próxima).
pub fn clean_old_executables() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let (Some(dir), Some(stem)) = (exe.parent(), exe.file_stem().and_then(|s| s.to_str())) else {
        return;
    };
    let prefix = format!("{stem}{OLD_SUFFIX}");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name.ends_with(".exe") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Tamanho e data do executável: muda quando outro é copiado por cima.
fn identity(exe: &Path) -> Option<String> {
    let meta = std::fs::metadata(exe).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(format!("{}:{modified}", meta.len()))
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;
    use std::path::Path;

    use anyhow::{Context as _, bail};
    use tauri::AppHandle;
    use windows::Win32::Foundation::{FreeLibrary, HMODULE, HWND};
    use windows::Win32::Storage::EnhancedStorage::{
        PKEY_AppUserModel_ID, PKEY_AppUserModel_RelaunchCommand,
        PKEY_AppUserModel_RelaunchDisplayNameResource, PKEY_AppUserModel_RelaunchIconResource,
    };
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::LibraryLoader::{
        BeginUpdateResourceW, EndUpdateResourceW, EnumResourceLanguagesW, EnumResourceNamesW,
        FindResourceExW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE, LoadLibraryExW,
        LoadResource, LockResource, SizeofResource, UpdateResourceW,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreForWindow,
    };
    use windows::Win32::UI::Shell::{
        SHCNE_ASSOCCHANGED, SHCNE_UPDATEITEM, SHCNF_IDLIST, SHCNF_PATHW, SHChangeNotify,
    };
    use windows::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};
    use windows::core::{BOOL, HSTRING, PCWSTR};

    use super::{IcoEntry, MARKER, OLD_SUFFIX, group_data, group_ids, identity, parse_ico};

    /// Propriedades da janela que a barra de tarefas lê: AUMID próprio e o ícone de
    /// "reabrir" (o Windows exige o comando e o nome junto, senão ignora o ícone).
    pub fn set_taskbar_icon(app: &AppHandle, ico: &Path) {
        let Some(window) = crate::window::main_window(app) else {
            return;
        };
        let Some(hwnd) = crate::window::hwnd(&window) else {
            return;
        };
        let exe = std::env::current_exe().unwrap_or_default();
        let mut command = format!("\"{}\"", exe.display());
        if let Some(id) = emberzap_desktop::profile() {
            command.push_str(&format!(" {} {id}", crate::accounts::PROFILE_ARG));
        }
        let icon = format!("{},0", ico.display());
        let name = {
            let state = tauri::Manager::state::<crate::state::AppState>(app);
            crate::accounts::title(&state)
        };
        let aumid = super::window_aumid();
        let run = move || {
            // SAFETY: `hwnd` é a janela principal, viva enquanto o app roda; as PROPVARIANT
            // vivem até o fim de cada `SetValue`.
            let result = (|| -> windows::core::Result<()> {
                let store: IPropertyStore =
                    unsafe { SHGetPropertyStoreForWindow(HWND(hwnd as *mut c_void))? };
                unsafe {
                    store.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(aumid.as_str()))?;
                    store.SetValue(
                        &PKEY_AppUserModel_RelaunchCommand,
                        &PROPVARIANT::from(command.as_str()),
                    )?;
                    store.SetValue(
                        &PKEY_AppUserModel_RelaunchDisplayNameResource,
                        &PROPVARIANT::from(name.as_str()),
                    )?;
                    store.SetValue(
                        &PKEY_AppUserModel_RelaunchIconResource,
                        &PROPVARIANT::from(icon.as_str()),
                    )?;
                    store.Commit()
                }
            })();
            match result {
                Ok(()) => log::info!("ícone da barra de tarefas aplicado"),
                Err(e) => log::warn!("ícone da barra de tarefas não aplicado: {e}"),
            }
        };
        // Propriedades de janela: na thread dela.
        if let Err(e) = app.run_on_main_thread(run) {
            log::warn!("ícone da barra de tarefas não aplicado: {e}");
        }
    }

    /// Regrava o ícone do `.exe` se ele ainda não tem o escolhido. Executável recém-copiado
    /// (outra identidade) com o "Padrão" escolhido já está certo e fica como está.
    pub fn sync_exe_icon(dir: &Path, ico: &[u8], is_default: bool) -> anyhow::Result<()> {
        let exe = std::env::current_exe().context("caminho do executável")?;
        let ident = identity(&exe).context("dados do executável")?;
        let key = format!("{:016x}", super::hash(ico));
        let marker = dir.join(MARKER);
        let done = std::fs::read_to_string(&marker).unwrap_or_default();
        let mut parts = done.split_whitespace();
        let (done_ident, done_key) = (parts.next(), parts.next());
        if done_ident == Some(ident.as_str()) {
            if done_key == Some(key.as_str()) {
                return Ok(());
            }
        } else if is_default {
            return Ok(());
        }
        let entries = parse_ico(ico).context(".ico inválido")?;
        let dir_of_exe = exe.parent().context("pasta do executável")?;
        let stem = exe
            .file_stem()
            .and_then(|s| s.to_str())
            .context("nome do executável")?;
        let fresh = dir_of_exe.join(format!("{stem}.icon-new.exe"));
        std::fs::copy(&exe, &fresh)
            .with_context(|| format!("copiando para {}", fresh.display()))?;
        if let Err(e) = write_icon_resources(&fresh, &entries) {
            let _ = std::fs::remove_file(&fresh);
            return Err(e);
        }
        // O em uso só pode ser renomeado: vai para `.icon-old[N].exe` e o novo toma o lugar.
        let old = (0..100)
            .map(|n| match n {
                0 => dir_of_exe.join(format!("{stem}{OLD_SUFFIX}.exe")),
                n => dir_of_exe.join(format!("{stem}{OLD_SUFFIX}{n}.exe")),
            })
            .find(|p| !p.exists() || std::fs::remove_file(p).is_ok())
            .context("sem nome livre para o executável antigo")?;
        std::fs::rename(&exe, &old).context("renomeando o executável em uso")?;
        if let Err(e) = std::fs::rename(&fresh, &exe) {
            let _ = std::fs::rename(&old, &exe);
            bail!("trocando o executável: {e}");
        }
        let new_ident = identity(&exe).context("dados do executável novo")?;
        std::fs::write(&marker, format!("{new_ident} {key}\n"))
            .with_context(|| format!("gravando {}", marker.display()))?;
        let path = HSTRING::from(exe.as_os_str());
        // SAFETY: `path` vive até o fim da chamada; os avisos não guardam o ponteiro.
        unsafe {
            SHChangeNotify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW,
                Some(path.as_ptr().cast()),
                None,
            );
            SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
        }
        log::info!("ícone do executável trocado");
        Ok(())
    }

    /// Nome de um recurso: número (`MAKEINTRESOURCE`) ou texto.
    #[derive(Clone)]
    enum ResName {
        Id(u16),
        Text(Vec<u16>),
    }

    impl ResName {
        /// SAFETY: `name` é um `PCWSTR` de recurso recebido de `EnumResourceNamesW`.
        unsafe fn from_raw(name: PCWSTR) -> Self {
            let raw = name.0 as usize;
            if raw >> 16 == 0 {
                Self::Id(raw as u16)
            } else {
                let mut text: Vec<u16> = unsafe { name.as_wide() }.to_vec();
                text.push(0);
                Self::Text(text)
            }
        }

        fn as_pcwstr(&self) -> PCWSTR {
            match self {
                Self::Id(id) => PCWSTR(*id as usize as *const u16),
                Self::Text(text) => PCWSTR(text.as_ptr()),
            }
        }
    }

    unsafe extern "system" fn collect_name(
        _: HMODULE,
        _: PCWSTR,
        name: PCWSTR,
        out: isize,
    ) -> BOOL {
        // SAFETY: `out` é o `&mut Vec<ResName>` passado em `EnumResourceNamesW`.
        let out = unsafe { &mut *(out as *mut Vec<ResName>) };
        out.push(unsafe { ResName::from_raw(name) });
        BOOL(1)
    }

    unsafe extern "system" fn collect_lang(
        _: HMODULE,
        _: PCWSTR,
        _: PCWSTR,
        lang: u16,
        out: isize,
    ) -> BOOL {
        // SAFETY: `out` é o `&mut Vec<u16>` passado em `EnumResourceLanguagesW`.
        unsafe { &mut *(out as *mut Vec<u16>) }.push(lang);
        BOOL(1)
    }

    /// Grupo de ícones principal do executável (o primeiro, que o Explorer mostra), o idioma
    /// dele, os ids que ele usa e todos os `RT_ICON` existentes.
    struct Current {
        group: ResName,
        lang: u16,
        old_ids: Vec<u16>,
        all_ids: Vec<u16>,
    }

    fn read_current(exe: &Path) -> anyhow::Result<Current> {
        let path = HSTRING::from(exe.as_os_str());
        // SAFETY: módulo carregado só como dados; liberado no fim.
        let module = unsafe {
            LoadLibraryExW(
                &path,
                None,
                LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
            )
        }
        .context("abrindo os recursos do executável")?;
        let result = (|| {
            let mut groups: Vec<ResName> = Vec::new();
            let mut icons: Vec<ResName> = Vec::new();
            // SAFETY: os callbacks só empurram para os vetores passados em `lparam`.
            unsafe {
                let _ = EnumResourceNamesW(
                    Some(module),
                    RT_GROUP_ICON,
                    Some(collect_name),
                    &mut groups as *mut _ as isize,
                );
                let _ = EnumResourceNamesW(
                    Some(module),
                    RT_ICON,
                    Some(collect_name),
                    &mut icons as *mut _ as isize,
                );
            }
            let group = groups.into_iter().next().context("executável sem ícone")?;
            let mut langs: Vec<u16> = Vec::new();
            // SAFETY: idem.
            unsafe {
                EnumResourceLanguagesW(
                    Some(module),
                    RT_GROUP_ICON,
                    group.as_pcwstr(),
                    Some(collect_lang),
                    &mut langs as *mut _ as isize,
                )
            }
            .context("idioma do ícone")?;
            let lang = langs.first().copied().unwrap_or(0);
            // SAFETY: recurso do módulo carregado; os bytes vivem enquanto ele estiver aberto
            // e são copiados antes do `FreeLibrary`.
            let old_ids = unsafe {
                let found = FindResourceExW(Some(module), RT_GROUP_ICON, group.as_pcwstr(), lang);
                if found.is_invalid() {
                    bail!("grupo de ícones não encontrado");
                }
                let size = SizeofResource(Some(module), found) as usize;
                let data = LoadResource(Some(module), found).context("lendo o grupo de ícones")?;
                let ptr = LockResource(data) as *const u8;
                if ptr.is_null() {
                    bail!("grupo de ícones vazio");
                }
                group_ids(std::slice::from_raw_parts(ptr, size))
            };
            let all_ids = icons
                .iter()
                .filter_map(|n| match n {
                    ResName::Id(id) => Some(*id),
                    ResName::Text(_) => None,
                })
                .collect();
            Ok(Current {
                group,
                lang,
                old_ids,
                all_ids,
            })
        })();
        // SAFETY: carregado acima.
        let _ = unsafe { FreeLibrary(module) };
        result
    }

    /// Imagens do grupo de ícones principal de `exe`, na ordem (para os testes).
    #[cfg(test)]
    pub fn read_icon_sizes(exe: &Path) -> anyhow::Result<Vec<u32>> {
        let current = read_current(exe)?;
        let path = HSTRING::from(exe.as_os_str());
        // SAFETY: módulo só como dados, liberado no fim; os tamanhos são copiados antes.
        unsafe {
            let module = LoadLibraryExW(
                &path,
                None,
                LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
            )?;
            let sizes = current
                .old_ids
                .iter()
                .map(|id| {
                    let found = FindResourceExW(
                        Some(module),
                        RT_ICON,
                        PCWSTR(*id as usize as *const u16),
                        current.lang,
                    );
                    SizeofResource(Some(module), found)
                })
                .collect();
            let _ = FreeLibrary(module);
            Ok(sizes)
        }
    }

    /// Troca as imagens do grupo de ícones principal de `exe` pelas de `entries`.
    pub(super) fn write_icon_resources(exe: &Path, entries: &[IcoEntry]) -> anyhow::Result<()> {
        let current = read_current(exe)?;
        // Reaproveita os ids do grupo antigo e, se faltar, usa ids acima de todos os existentes.
        let mut next = current.all_ids.iter().copied().max().unwrap_or(0);
        let ids: Vec<u16> = (0..entries.len())
            .map(|i| {
                current.old_ids.get(i).copied().unwrap_or_else(|| {
                    next += 1;
                    next
                })
            })
            .collect();
        let path = HSTRING::from(exe.as_os_str());
        // SAFETY: atualização do arquivo copiado (não do em uso); os dados vivem até o
        // `EndUpdateResourceW`, que grava ou descarta tudo de uma vez.
        unsafe {
            let update = BeginUpdateResourceW(&path, false).context("BeginUpdateResource")?;
            let result = (|| -> anyhow::Result<()> {
                for old in current.old_ids.iter().skip(entries.len()) {
                    UpdateResourceW(
                        update,
                        RT_ICON,
                        PCWSTR(*old as usize as *const u16),
                        current.lang,
                        None,
                        0,
                    )
                    .context("apagando ícone antigo")?;
                }
                for (entry, id) in entries.iter().zip(&ids) {
                    UpdateResourceW(
                        update,
                        RT_ICON,
                        PCWSTR(*id as usize as *const u16),
                        current.lang,
                        Some(entry.data.as_ptr().cast()),
                        entry.data.len() as u32,
                    )
                    .context("gravando ícone")?;
                }
                let group = group_data(entries, &ids);
                UpdateResourceW(
                    update,
                    RT_GROUP_ICON,
                    current.group.as_pcwstr(),
                    current.lang,
                    Some(group.as_ptr().cast()),
                    group.len() as u32,
                )
                .context("gravando o grupo de ícones")?;
                Ok(())
            })();
            let discard = result.is_err();
            let ended = EndUpdateResourceW(update, discard);
            result?;
            ended.context("EndUpdateResource")?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    use std::path::Path;

    use tauri::AppHandle;

    pub fn set_taskbar_icon(_app: &AppHandle, _ico: &Path) {}

    pub fn sync_exe_icon(_dir: &Path, _ico: &[u8], _is_default: bool) -> anyhow::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_ico_parses_and_round_trips_through_the_group() {
        let entries = parse_ico(DEFAULT_ICO).expect("icon.ico");
        assert!(!entries.is_empty());
        let ids: Vec<u16> = (1..=entries.len() as u16).collect();
        let group = group_data(&entries, &ids);
        assert_eq!(group.len(), 6 + entries.len() * 14);
        assert_eq!(group_ids(&group), ids);
    }

    #[test]
    fn generated_ico_has_every_size() {
        let big = RgbaImage::from_pixel(256, 256, image::Rgba([200, 90, 10, 255]));
        let small = RgbaImage::from_pixel(32, 32, image::Rgba([200, 90, 10, 255]));
        let ico = encode_ico(&big, &small).unwrap();
        let entries = parse_ico(&ico).unwrap();
        let sizes: Vec<u32> = entries
            .iter()
            .map(|e| {
                if e.width == 0 {
                    256
                } else {
                    u32::from(e.width)
                }
            })
            .collect();
        assert_eq!(sizes, ICO_SIZES);
        assert!(entries.iter().all(|e| e.data.starts_with(b"\x89PNG")));
    }

    /// Numa cópia do próprio executável de teste (que leva o ícone do app): grava o ícone
    /// novo e confere, lendo de volta, que o grupo principal passou a ter as imagens dele.
    #[cfg(windows)]
    #[test]
    fn exe_icon_is_rewritten_in_a_copy() {
        let exe = std::env::current_exe().unwrap();
        let dir = std::env::temp_dir().join(format!("emberzap-exe-icon-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join("app.exe");
        std::fs::copy(&exe, &copy).unwrap();
        if platform::read_icon_sizes(&copy).is_err() {
            // Executável de teste sem recurso de ícone: nada a conferir.
            eprintln!("sem recurso de ícone no executável de teste");
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let big = RgbaImage::from_pixel(256, 256, image::Rgba([10, 120, 220, 255]));
        let small = RgbaImage::from_pixel(32, 32, image::Rgba([10, 120, 220, 255]));
        let entries = parse_ico(&encode_ico(&big, &small).unwrap()).unwrap();
        platform::write_icon_resources(&copy, &entries).unwrap();
        let sizes = platform::read_icon_sizes(&copy).unwrap();
        let expected: Vec<u32> = entries.iter().map(|e| e.data.len() as u32).collect();
        assert_eq!(sizes, expected);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
