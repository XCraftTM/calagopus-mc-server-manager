//! [`ServerFs`] over the Wings file API.

use crate::mc::fs::{Entry, ServerFs};
use axum::http::StatusCode;
use tokio::io::AsyncReadExt;
use wings_api::client::{ApiHttpError, WingsClient};

pub struct WingsFs {
    pub client: std::sync::Arc<WingsClient>,
    pub server: uuid::Uuid,
}

fn is_missing(e: &ApiHttpError) -> bool {
    matches!(e, ApiHttpError::Http(StatusCode::NOT_FOUND, _))
}

#[async_trait::async_trait]
impl ServerFs for WingsFs {
    async fn read(&self, path: &str, max_size: u64) -> anyhow::Result<Option<Vec<u8>>> {
        let reader = match self
            .client
            .get_servers_server_files_contents(
                self.server,
                &wings_api::servers_server_files_contents::get::Query {
                    file: Some(path.into()),
                    max_size: Some(max_size),
                    ..Default::default()
                },
            )
            .await
        {
            Ok(r) => r,
            Err(e) if is_missing(&e) => return Ok(None),
            Err(ApiHttpError::Http(StatusCode::PAYLOAD_TOO_LARGE, _)) => {
                anyhow::bail!("{path} is larger than {} MiB", max_size / 1024 / 1024)
            }
            Err(e) => return Err(e.into()),
        };
        let mut buf = Vec::new();
        reader.take(max_size + 1).read_to_end(&mut buf).await?;
        if buf.len() as u64 > max_size {
            anyhow::bail!("{path} is larger than {} MiB", max_size / 1024 / 1024);
        }
        Ok(Some(buf))
    }

    async fn write(&self, path: &str, data: Vec<u8>) -> anyhow::Result<()> {
        self.client
            .post_servers_server_files_write(
                self.server,
                wings_api::client::AsyncRequestReader::new(std::io::Cursor::new(data)),
                &wings_api::servers_server_files_write::post::Query { file: Some(path.into()), ..Default::default() },
            )
            .await?;
        Ok(())
    }

    async fn list(&self, dir: &str) -> anyhow::Result<Option<Vec<Entry>>> {
        let mut out = Vec::new();
        let mut page = 1;
        loop {
            let resp = match self
                .client
                .get_servers_server_files_list(
                    self.server,
                    &wings_api::servers_server_files_list::get::Query {
                        directory: Some(if dir.is_empty() { "/".into() } else { dir.into() }),
                        per_page: Some(500),
                        page: Some(page),
                        ..Default::default()
                    },
                )
                .await
            {
                Ok(r) => r,
                Err(e) if is_missing(&e) => return Ok(None),
                Err(ApiHttpError::Http(StatusCode::EXPECTATION_FAILED, _)) => return Ok(None),
                Err(e) => return Err(e.into()),
            };
            let got = resp.entries.len();
            out.extend(resp.entries.into_iter().map(|e| Entry {
                name: e.name.to_string(),
                directory: e.directory,
                size: e.size,
                modified: e.modified.timestamp_millis(),
            }));
            if got < 500 || out.len() as u64 >= resp.total || page >= 200 {
                break;
            }
            page += 1;
        }
        Ok(Some(out))
    }

    async fn sha256(&self, path: &str) -> anyhow::Result<Option<String>> {
        let resp = match self
            .client
            .get_servers_server_files_fingerprints(
                self.server,
                &wings_api::servers_server_files_fingerprints::get::Query {
                    algorithm: Some(wings_api::Algorithm::Sha256),
                    files: Some(vec![path.into()]),
                    ..Default::default()
                },
            )
            .await
        {
            Ok(r) => r,
            Err(e) if is_missing(&e) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        Ok(resp.fingerprints.into_values().next().map(|v| v.to_string()))
    }

    async fn create_dir(&self, path: &str) -> anyhow::Result<()> {
        let (root, name) = match path.rsplit_once('/') {
            Some((r, n)) => (r.to_string(), n.to_string()),
            None => ("/".to_string(), path.to_string()),
        };
        match self
            .client
            .post_servers_server_files_create_directory(
                self.server,
                &wings_api::servers_server_files_create_directory::post::RequestBody {
                    root: root.into(),
                    name: name.into(),
                },
            )
            .await
        {
            Ok(_) => Ok(()),
            Err(ApiHttpError::Http(StatusCode::CONFLICT, _)) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    async fn delete(&self, dir: &str, names: &[String]) -> anyhow::Result<()> {
        self.client
            .post_servers_server_files_delete(
                self.server,
                &wings_api::servers_server_files_delete::post::RequestBody {
                    root: if dir.is_empty() { "/".into() } else { dir.into() },
                    files: names.iter().map(|n| n.as_str().into()).collect(),
                },
            )
            .await?;
        Ok(())
    }

    async fn rename(&self, dir: &str, from: &str, to: &str) -> anyhow::Result<()> {
        let r = self
            .client
            .put_servers_server_files_rename(
                self.server,
                &wings_api::servers_server_files_rename::put::RequestBody {
                    root: if dir.is_empty() { "/".into() } else { dir.into() },
                    files: vec![wings_api::servers_server_files_rename::put::RequestBodyFiles { from: from.into(), to: to.into() }],
                },
            )
            .await?;
        // Wings skips a rename whose target exists (or whose parent is missing)
        if r.renamed == 0 {
            anyhow::bail!("could not rename {from} to {to}");
        }
        Ok(())
    }

    async fn fingerprints(&self, paths: &[String], algorithm: &str) -> anyhow::Result<std::collections::HashMap<String, String>> {
        let algorithm = match algorithm {
            "sha1" => wings_api::Algorithm::Sha1,
            "sha256" => wings_api::Algorithm::Sha256,
            "curseforge" => wings_api::Algorithm::Curseforge,
            _ => anyhow::bail!("unknown algorithm"),
        };
        let mut out = std::collections::HashMap::new();
        for chunk in paths.chunks(40) {
            let resp = self
                .client
                .get_servers_server_files_fingerprints(
                    self.server,
                    &wings_api::servers_server_files_fingerprints::get::Query {
                        algorithm: Some(algorithm),
                        files: Some(chunk.iter().map(|p| p.as_str().into()).collect()),
                        ..Default::default()
                    },
                )
                .await?;
            for (k, v) in resp.fingerprints {
                // keyed by the path as asked (with or without a leading slash)
                let k = k.trim_start_matches('/').to_string();
                let path = chunk.iter().find(|p| p.trim_start_matches('/') == k || p.rsplit('/').next() == Some(k.as_str()));
                if let Some(p) = path {
                    out.insert(p.clone(), v.to_string());
                }
            }
        }
        Ok(out)
    }
}

/// Downloads a server file through Wings' signed download, like the panel's file manager does.
/// Unlike the contents API this also returns archives (zip resource packs).
pub async fn download_file(state: &shared::State, server: &shared::models::server::Server, path: &str, max_size: u64) -> anyhow::Result<Vec<u8>> {
    #[derive(serde::Serialize)]
    struct FileDownloadJwt<'a> {
        #[serde(flatten)]
        base: shared::jwt::BasePayload,
        file_path: &'a str,
        ignored_files: &'a [compact_str::CompactString],
        server_uuid: uuid::Uuid,
        unique_id: uuid::Uuid,
    }
    let node = server.node.fetch_cached(&state.database).await?;
    let now = chrono::Utc::now().timestamp();
    let token = node
        .create_jwt(
            &state.database,
            &state.jwt,
            &FileDownloadJwt {
                base: shared::jwt::BasePayload {
                    scope: "file-download".into(),
                    issuer: "panel".into(),
                    subject: None,
                    audience: Vec::new(),
                    expiration_time: Some(now + 300),
                    not_before: None,
                    issued_at: Some(now),
                    jwt_id: server.uuid.to_string().into(),
                },
                file_path: path,
                ignored_files: &[],
                server_uuid: server.uuid,
                unique_id: uuid::Uuid::new_v4(),
            },
        )
        .await?;
    let mut url = node.url.clone();
    url.set_path(&format!("{}/download/file", url.path().trim_end_matches('/')));
    url.set_query(Some(&format!("token={}", urlencoding::encode(&token))));
    let response = state.client.get(url).send().await?;
    if response.status() == StatusCode::NOT_FOUND {
        anyhow::bail!("{path} not found");
    }
    let mut response = response.error_for_status()?;
    let mut buf = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        buf.extend_from_slice(&chunk);
        if buf.len() as u64 > max_size {
            anyhow::bail!("{path} is larger than {} MiB", max_size / 1024 / 1024);
        }
    }
    Ok(buf)
}
