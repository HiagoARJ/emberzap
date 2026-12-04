//! Fotos e vídeos em HD ("envio duplo"): o celular manda a versão normal e logo depois a HD,
//! ligada à primeira. O WhatsApp oficial mostra uma mensagem só; aqui a mensagem principal
//! (a que recebe reações, respostas e recibos) fica com a mídia HD.

use anyhow::Result;
use emberzap_core::{Media, MessageKey};
use rusqlite::{Connection, named_params};

use super::{media_kind_code, path_to_sql};

/// Versão 8: junta os pares já gravados como duas mensagens. O par é reconhecido pela mesma
/// conversa, autor e legenda, mesma miniatura (o celular reaproveita a da versão normal), a HD
/// chegando até 10 s depois e com mais pixels. A principal fica com as colunas de mídia da HD
/// e a cópia sai (as reações dela, se houver, saem junto pela chave estrangeira).
pub(crate) const MIGRATION: &str = r#"
CREATE TEMP TABLE hd_pairs AS
SELECT a.rowid AS parent, MIN(b.rowid) AS child
FROM messages a JOIN messages b
  ON b.chat = a.chat AND b.from_me = a.from_me AND b.sender = a.sender AND b.id <> a.id
WHERE a.content_type = 1 AND b.content_type = 1
  AND a.media_kind = b.media_kind AND a.media_kind IN (0, 1)
  AND a.media_thumbnail IS NOT NULL AND a.media_thumbnail = b.media_thumbnail
  AND IFNULL(a.media_caption, '') = IFNULL(b.media_caption, '')
  AND b.timestamp BETWEEN a.timestamp AND a.timestamp + 10
  AND IFNULL(b.media_width * b.media_height, 0) > IFNULL(a.media_width * a.media_height, 0)
GROUP BY a.rowid;

-- Uma cópia só pode ter uma principal; e uma principal não pode ser cópia de outra.
DELETE FROM hd_pairs WHERE rowid NOT IN (SELECT MIN(rowid) FROM hd_pairs GROUP BY child);
DELETE FROM hd_pairs WHERE parent IN (SELECT child FROM hd_pairs);

UPDATE messages SET
  (media_mime, media_file_name, media_size, media_duration, media_width, media_height,
   media_local_path, media_opaque) =
  (SELECT c.media_mime, c.media_file_name, c.media_size, c.media_duration, c.media_width,
          c.media_height, c.media_local_path, c.media_opaque
   FROM hd_pairs h JOIN messages c ON c.rowid = h.child
   WHERE h.parent = messages.rowid)
WHERE rowid IN (SELECT parent FROM hd_pairs);

DELETE FROM messages WHERE rowid IN (SELECT child FROM hd_pairs);
DROP TABLE hd_pairs;
"#;

/// Troca a mídia da mensagem pela versão HD. Diferente de uma edição, o arquivo já baixado
/// (da versão normal) deixa de valer; legenda e miniatura vazias mantêm as anteriores.
/// `false` = a mensagem não existe ou não é mídia.
pub(crate) fn upgrade(conn: &Connection, key: &MessageKey, media: &Media) -> Result<bool> {
    let changed = conn
        .prepare_cached(
            "UPDATE messages SET \
                media_kind = :kind, media_mime = :mime, media_file_name = :file_name, \
                media_size = :size, media_duration = :duration, media_width = :width, \
                media_height = :height, \
                media_caption = COALESCE(NULLIF(:caption, ''), media_caption), \
                media_thumbnail = COALESCE(:thumbnail, media_thumbnail), \
                media_local_path = :local_path, media_sha256 = NULL, media_opaque = :opaque \
             WHERE chat = :chat AND id = :id AND from_me = :from_me AND content_type = 1",
        )?
        .execute(named_params! {
            ":kind": media_kind_code(media.kind),
            ":mime": media.mime,
            ":file_name": media.file_name,
            ":size": media.size.map(|s| s as i64),
            ":duration": media.duration_secs,
            ":width": media.width,
            ":height": media.height,
            ":caption": media.caption,
            ":thumbnail": media.thumbnail,
            ":local_path": media.local_path.as_deref().map(path_to_sql),
            ":opaque": media.opaque,
            ":chat": key.chat,
            ":id": key.id,
            ":from_me": key.from_me,
        })?;
    Ok(changed > 0)
}
