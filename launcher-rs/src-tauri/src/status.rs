//! État du serveur Minecraft (joueurs connectés, latence) via le protocole « Server List Ping ».

use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    pub online: bool,
    pub players: u32,
    pub max_players: u32,
    pub ping_ms: u32,
    pub version: String,
}

impl ServerStatus {
    fn offline() -> Self {
        Self { online: false, players: 0, max_players: 0, ping_ms: 0, version: String::new() }
    }
}

fn write_varint(buf: &mut Vec<u8>, mut v: i32) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v = ((v as u32) >> 7) as i32;
        if v != 0 {
            b |= 0x80;
        }
        buf.push(b);
        if v == 0 {
            break;
        }
    }
}

async fn read_varint(s: &mut TcpStream) -> std::io::Result<i32> {
    let mut out = 0i32;
    for i in 0..5 {
        let b = s.read_u8().await?;
        out |= ((b & 0x7f) as i32) << (7 * i);
        if b & 0x80 == 0 {
            return Ok(out);
        }
    }
    Err(std::io::Error::other("varint trop long"))
}

fn packet(id: i32, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    write_varint(&mut body, id);
    body.extend_from_slice(payload);
    let mut out = Vec::new();
    write_varint(&mut out, body.len() as i32);
    out.extend(body);
    out
}

async fn ping_inner(host: &str, port: u16) -> std::io::Result<ServerStatus> {
    let start = Instant::now();
    let mut s = TcpStream::connect((host, port)).await?;
    let ping_ms = start.elapsed().as_millis() as u32;
    s.set_nodelay(true)?;

    let mut hs = Vec::new();
    write_varint(&mut hs, 763); // 1.20.1
    write_varint(&mut hs, host.len() as i32);
    hs.extend_from_slice(host.as_bytes());
    hs.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut hs, 1);
    s.write_all(&packet(0, &hs)).await?;
    s.write_all(&packet(0, &[])).await?;

    let _len = read_varint(&mut s).await?;
    let id = read_varint(&mut s).await?;
    if id != 0 {
        return Err(std::io::Error::other("réponse inattendue"));
    }
    let str_len = read_varint(&mut s).await?;
    if !(0..=1 << 20).contains(&str_len) {
        return Err(std::io::Error::other("réponse trop longue"));
    }
    let mut data = vec![0u8; str_len as usize];
    s.read_exact(&mut data).await?;
    let v: Value = serde_json::from_slice(&data).map_err(std::io::Error::other)?;
    Ok(ServerStatus {
        online: true,
        players: v.pointer("/players/online").and_then(Value::as_u64).unwrap_or(0) as u32,
        max_players: v.pointer("/players/max").and_then(Value::as_u64).unwrap_or(0) as u32,
        ping_ms,
        version: v.pointer("/version/name").and_then(Value::as_str).unwrap_or("").to_string(),
    })
}

pub async fn ping(host: &str, port: u16) -> ServerStatus {
    match tokio::time::timeout(Duration::from_secs(6), ping_inner(host, port)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => {
            tracing::debug!("Serveur {host}:{port} injoignable : {e}");
            ServerStatus::offline()
        }
        Err(_) => ServerStatus::offline(),
    }
}
