//! Comandos IPC de Canais (`channelInfo`, busca/recomendados, seguir, convite, criar) e o
//! DTO `ChannelInfo` de `types.ts`. Os canais seguidos já aparecem em `list_chats`.

use std::path::PathBuf;

use ferrozap_core::{self as core, ChannelCommand, Command, parse_channel_link};
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::dto::Jid;
use crate::state::AppState;
use crate::status::{REPLY_TIMEOUT, Res, ask, blocking};

/// Limites do WhatsApp para o nome e a descrição do canal.
const MAX_NAME: usize = 100;
const MAX_DESCRIPTION: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ChannelRole {
    Owner,
    Admin,
    Subscriber,
    Guest,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelInfo {
    pub jid: Jid,
    pub name: String,
    pub description: Option<String>,
    pub avatar_url: Option<String>,
    pub subscribers: Option<u64>,
    pub verified: bool,
    pub role: ChannelRole,
    pub invite_code: Option<String>,
}

fn role(role: core::ChannelRole) -> ChannelRole {
    match role {
        core::ChannelRole::Owner => ChannelRole::Owner,
        core::ChannelRole::Admin => ChannelRole::Admin,
        core::ChannelRole::Subscriber => ChannelRole::Subscriber,
        core::ChannelRole::Guest => ChannelRole::Guest,
    }
}

fn dto(app: &AppHandle, info: core::ChannelInfo) -> ChannelInfo {
    let state = app.state::<AppState>();
    let avatar_url = info
        .avatar_path
        .as_deref()
        .filter(|p| p.is_file())
        .and_then(|p| state.assets.url(p));
    ChannelInfo {
        jid: info.jid,
        name: info.name,
        description: info.description,
        avatar_url,
        subscribers: info.subscribers,
        verified: info.verified,
        role: role(info.role),
        invite_code: info.invite_code,
    }
}

async fn dtos(app: AppHandle, infos: Vec<core::ChannelInfo>) -> Res<Vec<ChannelInfo>> {
    // `is_file` de cada foto: fora da thread do IPC.
    blocking(move || Ok(infos.into_iter().map(|info| dto(&app, info)).collect())).await
}

fn channel_jid(jid: &str) -> Res<String> {
    let jid = jid.trim();
    if !jid.ends_with("@newsletter") {
        return Err("Canal não encontrado.".into());
    }
    Ok(jid.to_owned())
}

#[tauri::command]
pub async fn channel_info(app: AppHandle, jid: String) -> Res<ChannelInfo> {
    let jid = channel_jid(&jid)?;
    let info = ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Channel(ChannelCommand::Info { jid, reply })
    })
    .await?;
    log::debug!(
        "channel_info: {:?}, {:?} seguidores",
        info.role,
        info.subscribers
    );
    Ok(dtos(app, vec![info]).await?.remove(0))
}

#[tauri::command]
pub async fn search_channels(app: AppHandle, query: String) -> Res<Vec<ChannelInfo>> {
    let query = query.trim().to_owned();
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let infos = ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Channel(ChannelCommand::Search { query, reply })
    })
    .await?;
    dtos(app, infos).await
}

#[tauri::command]
pub async fn recommended_channels(app: AppHandle) -> Res<Vec<ChannelInfo>> {
    let infos = ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Channel(ChannelCommand::Recommended { reply })
    })
    .await?;
    dtos(app, infos).await
}

#[tauri::command]
pub async fn follow_channel(app: AppHandle, jid: String) -> Res<()> {
    let jid = channel_jid(&jid)?;
    ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Channel(ChannelCommand::Follow { jid, reply })
    })
    .await
}

#[tauri::command]
pub async fn unfollow_channel(app: AppHandle, jid: String) -> Res<()> {
    let jid = channel_jid(&jid)?;
    ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Channel(ChannelCommand::Unfollow { jid, reply })
    })
    .await
}

#[tauri::command]
pub async fn channel_from_link(app: AppHandle, link: String) -> Res<ChannelInfo> {
    let code = parse_channel_link(&link).ok_or("Esse link não é de um canal do WhatsApp.")?;
    let info = ask(&app, REPLY_TIMEOUT, |reply| {
        Command::Channel(ChannelCommand::FromInvite { code, reply })
    })
    .await?;
    Ok(dtos(app, vec![info]).await?.remove(0))
}

/// Nome e descrição já validados.
fn channel_texts(name: &str, description: Option<String>) -> Res<(String, Option<String>)> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("Dê um nome ao canal.".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("O nome do canal aceita até {MAX_NAME} caracteres."));
    }
    let description = description
        .map(|d| d.trim().to_owned())
        .filter(|d| !d.is_empty());
    if description
        .as_ref()
        .is_some_and(|d| d.chars().count() > MAX_DESCRIPTION)
    {
        return Err(format!(
            "A descrição do canal aceita até {MAX_DESCRIPTION} caracteres."
        ));
    }
    Ok((name, description))
}

#[tauri::command]
pub async fn create_channel(
    app: AppHandle,
    name: String,
    description: Option<String>,
    picture_path: Option<String>,
) -> Res<ChannelInfo> {
    let (name, description) = channel_texts(&name, description)?;
    let picture_jpeg = match picture_path.filter(|p| !p.trim().is_empty()) {
        Some(path) => {
            Some(blocking(move || crate::commands::profile_jpeg(&PathBuf::from(path))).await?)
        }
        None => None,
    };
    let info = ask(&app, REPLY_TIMEOUT * 2, |reply| {
        Command::Channel(ChannelCommand::Create {
            name,
            description,
            picture_jpeg,
            reply,
        })
    })
    .await?;
    Ok(dtos(app, vec![info]).await?.remove(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn channel_info_matches_the_contract() {
        let info = ChannelInfo {
            jid: "1@newsletter".into(),
            name: "Canal".into(),
            description: None,
            avatar_url: None,
            subscribers: Some(3),
            verified: true,
            role: ChannelRole::Subscriber,
            invite_code: Some("0029VaABCDEFGHIJ".into()),
        };
        assert_eq!(
            serde_json::to_value(&info).unwrap(),
            json!({
                "jid": "1@newsletter",
                "name": "Canal",
                "description": null,
                "avatarUrl": null,
                "subscribers": 3,
                "verified": true,
                "role": "subscriber",
                "inviteCode": "0029VaABCDEFGHIJ"
            })
        );
    }

    #[test]
    fn names_are_validated() {
        assert_eq!(
            channel_texts("  Rust  ", Some("  ".into())),
            Ok(("Rust".into(), None))
        );
        assert!(channel_texts(" ", None).is_err());
        assert!(channel_texts(&"a".repeat(101), None).is_err());
        assert!(channel_jid("5511@s.whatsapp.net").is_err());
        assert_eq!(channel_jid(" 1@newsletter "), Ok("1@newsletter".into()));
    }
}
