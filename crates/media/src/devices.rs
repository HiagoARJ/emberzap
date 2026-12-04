//! Listagem e escolha de dispositivos de áudio (microfone e saída).
//!
//! A escolha é guardada como o `DeviceId` do cpal em texto. Um id que não existe mais (fone
//! desconectado desde que a configuração foi salva) ou que não é válido cai no dispositivo
//! padrão com um aviso no log, para o áudio nunca parar por causa de uma configuração velha.

use std::str::FromStr;

use anyhow::{Context, Result, anyhow};
use cpal::DeviceId;
use cpal::traits::{DeviceTrait, HostTrait};

/// Um dispositivo de áudio. `id` é o `DeviceId` do cpal em texto (`Display`/`FromStr` fazem
/// a ida e volta); é o valor a guardar nas configurações.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    /// Nome para mostrar (ex.: "Alto-falantes (Realtek(R) Audio)").
    pub name: String,
    /// É o padrão atual do sistema para esta direção.
    pub is_default: bool,
}

/// Microfones disponíveis agora. Consulta cada dispositivo (dezenas de ms no total): chame
/// fora da thread da UI ou só ao abrir a tela de configurações.
pub fn input_devices() -> Result<Vec<AudioDevice>> {
    list(Direction::Input)
}

/// Saídas de áudio disponíveis agora. Mesmo custo de [`input_devices`].
pub fn output_devices() -> Result<Vec<AudioDevice>> {
    list(Direction::Output)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    Input,
    Output,
}

impl Direction {
    fn default_device(self, host: &cpal::Host) -> Option<cpal::Device> {
        match self {
            Self::Input => host.default_input_device(),
            Self::Output => host.default_output_device(),
        }
    }

    fn supports(self, device: &cpal::Device) -> bool {
        match self {
            Self::Input => device.supports_input(),
            Self::Output => device.supports_output(),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Input => "entrada",
            Self::Output => "saída",
        }
    }

    fn missing(self) -> &'static str {
        match self {
            Self::Input => "nenhum microfone encontrado",
            Self::Output => "nenhum dispositivo de saída de áudio encontrado",
        }
    }
}

fn list(dir: Direction) -> Result<Vec<AudioDevice>> {
    let host = cpal::default_host();
    let default_id = dir.default_device(&host).and_then(|d| d.id().ok());
    let devices = host
        .devices()
        .with_context(|| format!("listando dispositivos de {}", dir.label()))?;
    let mut out = Vec::new();
    for device in devices.filter(|d| dir.supports(d)) {
        // Sem id não há como guardar a escolha; o dispositivo provavelmente acabou de sumir.
        let Ok(id) = device.id() else { continue };
        let text_id = id.to_string();
        let name = device
            .description()
            .ok()
            .map(|d| d.name().trim().to_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| text_id.clone());
        out.push(AudioDevice {
            is_default: default_id.as_ref() == Some(&id),
            id: text_id,
            name,
        });
    }
    Ok(out)
}

/// Dispositivo `id` ou, se `None`/desconhecido/inválido, o padrão do sistema. O `bool` diz se
/// o dispositivo devolvido é o escolhido (`false` = padrão).
pub(crate) fn resolve(dir: Direction, id: Option<&str>) -> Result<(cpal::Device, bool)> {
    let host = cpal::default_host();
    if let Some(id) = id.map(str::trim).filter(|s| !s.is_empty()) {
        match find(&host, dir, id) {
            Ok(device) => return Ok((device, true)),
            Err(e) => log::warn!("{e:#}; usando o dispositivo de {} padrão", dir.label()),
        }
    }
    let device = dir
        .default_device(&host)
        .ok_or_else(|| anyhow!(dir.missing()))?;
    Ok((device, false))
}

fn find(host: &cpal::Host, dir: Direction, id: &str) -> Result<cpal::Device> {
    let parsed =
        DeviceId::from_str(id).with_context(|| format!("id de dispositivo inválido {id:?}"))?;
    host.device_by_id(&parsed)
        // `device_by_id` procura nas duas direções; um id de microfone não serve de saída.
        .filter(|d| dir.supports(d))
        .ok_or_else(|| anyhow!("dispositivo de {} {id:?} não encontrado", dir.label()))
}

/// Resolve o dispositivo e chama `open` nele. Se o escolhido existe mas não abre (desconectado
/// entre a busca e a abertura, ocupado em modo exclusivo...), tenta o padrão antes de desistir.
pub(crate) fn open_with_fallback<T>(
    dir: Direction,
    id: Option<&str>,
    mut open: impl FnMut(&cpal::Device) -> Result<T>,
) -> Result<T> {
    let (device, chosen) = resolve(dir, id)?;
    match open(&device) {
        Ok(v) => Ok(v),
        Err(e) if chosen => {
            log::warn!(
                "dispositivo de {} escolhido falhou ({e:#}); usando o padrão",
                dir.label()
            );
            let (fallback, _) = resolve(dir, None)?;
            open(&fallback)
        }
        Err(e) => Err(e),
    }
}
