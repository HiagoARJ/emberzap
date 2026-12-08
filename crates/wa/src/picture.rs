//! Foto de perfil: a miniatura (lista, balões) e a foto em tamanho cheio (ver ampliada).
//!
//! A consulta da biblioteca já leva o token de privacidade, mas não diz de onde a pessoa é
//! conhecida. Para quem não está na agenda (participantes de grupo, sobretudo), o WhatsApp só
//! entrega a foto quando o pedido cita um grupo em comum (`common_gid`, como o WhatsApp Web) e,
//! nos grupos endereçados por LID, pelo LID da pessoa. Sem foto na primeira tentativa, tenta
//! assim; se o servidor ignorar o atributo, o resultado é o mesmo de antes.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use emberzap_core::{Contact, Event, Jid as JidText};
use whatsapp_rust::http::HttpRequest;
use whatsapp_rust::wacore::request::InfoQuery;
use whatsapp_rust::wacore_binary::NodeContent;
use whatsapp_rust::{Jid, NodeBuilder, Server};

use crate::ctx::Ctx;
use crate::media;
use crate::outbound::{blocking, forget_avatar, parse_jid, with_store, write_atomically};

/// Onde baixar a foto (o `url` vem do servidor) e o id dela, que muda quando a pessoa troca.
pub(crate) struct Picture {
    pub id: String,
    pub url: String,
}

/// Consulta a foto de `target`: primeiro como a biblioteca faz, depois citando o grupo em comum.
pub(crate) async fn lookup(
    ctx: &Ctx,
    target: &Jid,
    full: bool,
    group: Option<&str>,
) -> Result<Option<Picture>> {
    let found = ctx
        .client
        .contacts()
        .get_profile_picture(target, !full)
        .await
        .context("consulta da foto falhou")?;
    if let Some(picture) = found {
        return Ok(Some(Picture {
            id: picture.id,
            url: picture.url,
        }));
    }
    let Some(group) = group.filter(|g| g.ends_with("@g.us")) else {
        return Ok(None);
    };
    let mut targets = vec![target.clone()];
    if target.is_pn()
        && let Ok(Some(entry)) = ctx.client.get_lid_pn_entry(target).await
    {
        targets.push(Jid::lid(&*entry.lid));
    }
    for jid in targets {
        match query_with_group(ctx, &jid, full, group).await {
            Ok(Some(picture)) => return Ok(Some(picture)),
            Ok(None) => {}
            Err(e) => log::debug!("foto pelo grupo em comum: {e:#}"),
        }
    }
    Ok(None)
}

/// `<iq xmlns="w:profile:picture" type="get" target="…"><picture type="preview|image"
/// query="url" common_gid="…@g.us"/></iq>`.
async fn query_with_group(
    ctx: &Ctx,
    target: &Jid,
    full: bool,
    group: &str,
) -> Result<Option<Picture>> {
    let picture = NodeBuilder::new("picture")
        .attr("type", if full { "image" } else { "preview" })
        .attr("query", "url")
        .attr("common_gid", group)
        .build();
    let query = InfoQuery::get(
        "w:profile:picture",
        Jid::new("", Server::Pn),
        Some(NodeContent::Nodes(vec![picture])),
    )
    .with_target_ref(target);
    let response = ctx
        .client
        .send_iq(query)
        .await
        .context("o WhatsApp não respondeu a foto")?;
    let node = response.get();
    let Some(picture) = node.get_optional_child("picture") else {
        return Ok(None);
    };
    if picture.get_optional_child("error").is_some() {
        return Ok(None);
    }
    let attr = |name: &str| picture.get_attr(name).map(|v| v.as_str().into_owned());
    match (attr("id"), attr("url")) {
        (Some(id), Some(url)) if !url.is_empty() => Ok(Some(Picture { id, url })),
        _ => Ok(None),
    }
}

async fn download(ctx: &Ctx, url: String) -> Result<Vec<u8>> {
    let response = ctx
        .client
        .http_client
        .execute(HttpRequest::get(url))
        .await
        .context("download da foto falhou")?;
    if !(200..300).contains(&response.status_code) {
        bail!(
            "download da foto falhou com status {}",
            response.status_code
        );
    }
    Ok(response.body)
}

/// Baixa a miniatura atual; sem foto (removida ou escondida pela privacidade), esquece a
/// gravada. Também usado quando chega aviso de troca de foto.
pub(crate) async fn fetch_avatar(ctx: &Ctx, jid: JidText, group: Option<JidText>) -> Result<()> {
    let target = parse_jid(&jid)?;
    let Some(picture) = lookup(ctx, &target, false, group.as_deref()).await? else {
        return forget_avatar(ctx, &jid).await;
    };

    let path = ctx
        .avatar_dir
        .join(media::avatar_file_name(&jid, &picture.id));
    let lookup_jid = jid.clone();
    let previous = with_store(ctx, move |store| store.get_contact(&lookup_jid))
        .await?
        .and_then(|contact| contact.avatar_path);
    if previous.as_deref() == Some(path.as_path()) {
        let probe = path.clone();
        if blocking(move || Ok(probe.is_file())).await? {
            return Ok(());
        }
    }

    let body = download(ctx, picture.url).await?;
    let target_path = path.clone();
    blocking(move || write_atomically(&target_path, &body)).await?;

    let contact = Contact {
        jid,
        name: None,
        push_name: None,
        avatar_path: Some(path.clone()),
    };
    with_store(ctx, move |store| store.upsert_contact(&contact)).await?;
    if let Some(old) = previous.filter(|old| *old != path) {
        crate::outbound::remove_avatar_file(ctx, old).await;
    }
    ctx.emit(Event::ContactsChanged);
    Ok(())
}

/// A foto em tamanho cheio, em `avatars\full\` (uma por pessoa: a anterior sai). `None` = sem
/// foto, ou escondida pela privacidade.
pub(crate) async fn fetch_full(
    ctx: &Ctx,
    jid: JidText,
    group: Option<JidText>,
) -> Result<Option<PathBuf>> {
    let target = parse_jid(&jid)?;
    let Some(picture) = lookup(ctx, &target, true, group.as_deref()).await? else {
        return Ok(None);
    };
    let dir = ctx.avatar_dir.join("full");
    let stem = media::sanitize_file_stem(&jid);
    let path = dir.join(media::avatar_file_name(&jid, &picture.id));
    let probe = path.clone();
    if blocking(move || Ok(probe.is_file())).await? {
        return Ok(Some(path));
    }
    let body = download(ctx, picture.url).await?;
    let (target_path, keep) = (path.clone(), path.clone());
    blocking(move || {
        write_atomically(&target_path, &body)?;
        // Fotos antigas da mesma pessoa saem.
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let other = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if other != keep
                    && (name == format!("{stem}.jpg") || name.starts_with(&format!("{stem}-")))
                {
                    let _ = std::fs::remove_file(other);
                }
            }
        }
        Ok(())
    })
    .await?;
    Ok(Some(path))
}
