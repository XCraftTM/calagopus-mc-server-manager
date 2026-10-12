//! Server List Ping through a Wings TCP tunnel: tells whether the server accepts connections, how many
//! players are on and (for small servers) who.

use serde::Serialize;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

#[derive(Serialize, Clone, Debug, Default, utoipa::ToSchema)]
pub struct PingResult {
    pub online: i64,
    pub max: i64,
    pub version: Option<String>,
    pub protocol: Option<i64>,
    /// Player names + uuids from the status sample (vanilla shows at most 12).
    pub sample: Vec<(String, String)>,
    #[schema(value_type = Object)]
    pub motd: serde_json::Value,
    pub favicon: Option<String>,
}

async fn write_varint<W: AsyncWrite + Unpin>(w: &mut W, mut value: i32) -> std::io::Result<()> {
    loop {
        let mut byte = (value & 0x7F) as u8;
        value = ((value as u32) >> 7) as i32;
        if value != 0 {
            byte |= 0x80;
        }
        w.write_all(&[byte]).await?;
        if value == 0 {
            return Ok(());
        }
    }
}

async fn read_varint<R: AsyncRead + Unpin>(r: &mut R) -> std::io::Result<i32> {
    let mut result = 0i32;
    let mut shift = 0u32;
    loop {
        let byte = r.read_u8().await?;
        result |= ((byte & 0x7F) as i32) << shift;
        if byte & 0x80 == 0 {
            return Ok(result);
        }
        shift += 7;
        if shift >= 35 {
            return Err(std::io::Error::other("varint too long"));
        }
    }
}

pub async fn ping(client: &wings_api::client::WingsClient, server: uuid::Uuid, port: u16) -> anyhow::Result<PingResult> {
    let fut = async {
        let mut tunnel = client.open_tunnel_tcp(server, port).await.map_err(anyhow::Error::from)?;
        let mut body = Vec::new();
        write_varint(&mut body, 0x00).await?;
        write_varint(&mut body, -1).await?;
        write_varint(&mut body, 9).await?;
        body.extend_from_slice(b"localhost");
        body.extend_from_slice(&port.to_be_bytes());
        write_varint(&mut body, 1).await?;
        write_varint(&mut tunnel, body.len() as i32).await?;
        tunnel.write_all(&body).await?;
        write_varint(&mut tunnel, 1).await?;
        write_varint(&mut tunnel, 0x00).await?;
        tunnel.flush().await?;
        let _len = read_varint(&mut tunnel).await?;
        let _id = read_varint(&mut tunnel).await?;
        let json_len = read_varint(&mut tunnel).await?;
        if !(0..=1024 * 1024).contains(&json_len) {
            anyhow::bail!("invalid status response");
        }
        let mut json = vec![0u8; json_len as usize];
        tunnel.read_exact(&mut json).await?;
        Ok::<serde_json::Value, anyhow::Error>(serde_json::from_slice(&json)?)
    };
    let status = tokio::time::timeout(std::time::Duration::from_secs(4), fut)
        .await
        .map_err(|_| anyhow::anyhow!("server did not answer the status ping"))??;
    Ok(PingResult {
        online: status["players"]["online"].as_i64().unwrap_or(0),
        max: status["players"]["max"].as_i64().unwrap_or(0),
        version: status["version"]["name"].as_str().map(str::to_string),
        protocol: status["version"]["protocol"].as_i64(),
        sample: status["players"]["sample"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| Some((p["name"].as_str()?.to_string(), p["id"].as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default(),
        motd: status["description"].clone(),
        favicon: status["favicon"].as_str().filter(|f| f.starts_with("data:image/png;base64,")).map(str::to_string),
    })
}
