// 服务器管理模块：数据模型、持久化、Git 操作、状态检测
use chrono::Utc;
use git2::{Cred, FetchOptions, ProxyOptions, Repository};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::RwLock;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub server_address: String,
    pub git_url: String,
    pub qq_group: Option<String>,
    pub description: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

static SERVERS: LazyLock<RwLock<Vec<Server>>> = LazyLock::new(|| RwLock::new(Vec::new()));
static SERVERS_FILE: LazyLock<PathBuf> = LazyLock::new(|| {
    std::env::current_dir()
        .unwrap()
        .join("data")
        .join("config")
        .join("servers.json")
});

/// 每个服务器独立的游戏文件目录
pub fn server_game_dir(server_id: &str) -> PathBuf {
    std::env::current_dir()
        .unwrap()
        .join("data")
        .join("servers")
        .join(server_id)
}

// ── 持久化 ──

fn save_servers() {
    let servers = SERVERS.read().unwrap().clone();
    if let Some(parent) = SERVERS_FILE.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&servers) {
        let _ = std::fs::write(&*SERVERS_FILE, json);
    }
}

fn load_servers() {
    if !SERVERS_FILE.exists() {
        return;
    }
    if let Ok(content) = std::fs::read_to_string(&*SERVERS_FILE) {
        if let Ok(servers) = serde_json::from_str::<Vec<Server>>(&content) {
            *SERVERS.write().unwrap() = servers;
        }
    }
}

pub fn init_servers() {
    load_servers();
}

// ── CRUD ──

pub fn list_servers() -> Vec<Server> {
    SERVERS.read().unwrap().clone()
}

pub fn get_server(id: &str) -> Option<Server> {
    SERVERS.read().unwrap().iter().find(|s| s.id == id).cloned()
}

pub fn add_server(server: Server) -> Server {
    SERVERS.write().unwrap().push(server.clone());
    save_servers();
    server
}

pub fn update_server(id: &str, mut updated: Server) -> Option<Server> {
    let result = {
        let mut servers = SERVERS.write().unwrap();
        if let Some(s) = servers.iter_mut().find(|s| s.id == id) {
            updated.id = id.to_string();
            updated.created_at = s.created_at;
            updated.updated_at = Utc::now().timestamp() as u64;
            *s = updated.clone();
            Some(updated)
        } else {
            None
        }
    }; // write lock dropped here
    if result.is_some() {
        save_servers();
    }
    result
}

pub fn delete_server(id: &str) -> bool {
    let deleted = {
        let mut servers = SERVERS.write().unwrap();
        let len = servers.len();
        servers.retain(|s| s.id != id);
        servers.len() != len
    }; // write lock dropped here
    if deleted {
        save_servers();
        true
    } else {
        false
    }
}

/// 返回服务器目录路径（用于异步清理），即使服务器已从列表删除也可用
pub fn remove_server_dir(id: &str) -> PathBuf {
    let dir = server_game_dir(id);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

pub fn import_servers(json: &str) -> Result<Vec<Server>, serde_json::Error> {
    let imported: Vec<Server> = serde_json::from_str(json)?;
    {
        let mut servers = SERVERS.write().unwrap();
        for s in imported {
            if !servers.iter().any(|existing| existing.id == s.id) {
                servers.push(s);
            }
        }
    } // write lock dropped
    save_servers();
    Ok(SERVERS.read().unwrap().clone())
}

pub fn export_servers() -> String {
    let servers = SERVERS.read().unwrap();
    serde_json::to_string_pretty(&*servers).unwrap_or_else(|_| "[]".to_string())
}

// ── Git 操作 ──

#[derive(Debug, Clone, Serialize)]
pub struct ServerGitStatus {
    pub cloned: bool,
    pub branch: Option<String>,
    pub commit: Option<String>,
}

#[derive(Debug)]
pub enum ServerGitError {
    Git(git2::Error),
    Io(std::io::Error),
    Cancelled,
}

impl std::fmt::Display for ServerGitError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Git(e) => write!(f, "Git 错误: {}", e),
            Self::Io(e) => write!(f, "IO 错误: {}", e),
            Self::Cancelled => write!(f, "操作已取消"),
        }
    }
}

pub fn get_git_status(server_id: &str) -> ServerGitStatus {
    let dir = server_game_dir(server_id);
    if !dir.join(".git").exists() {
        return ServerGitStatus { cloned: false, branch: None, commit: None };
    }
    match Repository::open(&dir) {
        Ok(repo) => {
            let branch = repo.head().ok().and_then(|h| h.shorthand().map(|s| s.to_string()));
            let commit = repo.head().ok().and_then(|h| h.target().map(|t| t.to_string()));
            ServerGitStatus { cloned: true, branch, commit }
        }
        Err(_) => ServerGitStatus { cloned: false, branch: None, commit: None },
    }
}

pub fn clone_server(server_id: &str, progress_cb: impl Fn(&str, usize, usize)) -> Result<(), ServerGitError> {
    let server = get_server(server_id).ok_or(ServerGitError::Io(
        std::io::Error::new(std::io::ErrorKind::NotFound, "服务器不存在")
    ))?;
    let dir = server_game_dir(server_id);
    let _ = std::fs::create_dir_all(&dir);

    progress_cb("开始克隆仓库...", 0, 0);
    let cb = &progress_cb;
    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.transfer_progress(move |stats| {
        let total = stats.total_objects();
        let downloaded = stats.received_objects();
        if downloaded == total { cb("下载完成，正在检出...", downloaded, total); }
        else { cb(&format!("正在下载... {}/{}", downloaded, total), downloaded, total); }
        true
    });
    callbacks.credentials(|_url, _username_from_url, _allowed_types| {
        Cred::ssh_key_from_agent("git").or_else(|_| Cred::default())
    });
    let mut fetch_opts = FetchOptions::new();
    fetch_opts.remote_callbacks(callbacks);
    let mut proxy_opts = ProxyOptions::new();
    proxy_opts.auto();
    fetch_opts.proxy_options(proxy_opts);
    let mut builder = git2::build::RepoBuilder::new();
    builder.fetch_options(fetch_opts);
    builder.clone(&server.git_url, &dir).map_err(ServerGitError::Git)?;
    progress_cb("克隆完成", 1, 1);
    Ok(())
}

pub fn pull_server(server_id: &str, progress_cb: impl Fn(&str, usize, usize)) -> Result<(), ServerGitError> {
    let dir = server_game_dir(server_id);
    let repo = Repository::open(&dir).map_err(ServerGitError::Git)?;

    progress_cb("正在检查更新...", 0, 0);
    let cb = &progress_cb;
    let mut callbacks = git2::RemoteCallbacks::new();
    callbacks.transfer_progress(move |stats| {
        let total = stats.total_objects();
        let downloaded = stats.received_objects();
        cb(&format!("正在更新... {}/{}", downloaded, total), downloaded, total);
        true
    });
    callbacks.credentials(|_url, _username_from_url, _allowed_types| {
        Cred::ssh_key_from_agent("git").or_else(|_| Cred::default())
    });
    let mut fetch_opts = FetchOptions::new();
    fetch_opts.remote_callbacks(callbacks);
    let mut proxy_opts = ProxyOptions::new();
    proxy_opts.auto();
    fetch_opts.proxy_options(proxy_opts);

    repo.find_remote("origin").map_err(ServerGitError::Git)?
        .fetch(&["main"], Some(&mut fetch_opts), None)
        .map_err(ServerGitError::Git)?;

    let fetch_head = repo.find_reference("FETCH_HEAD").map_err(ServerGitError::Git)?;
    let fetch_commit = repo.reference_to_annotated_commit(&fetch_head).map_err(ServerGitError::Git)?;
    let analysis = repo.merge_analysis(&[&fetch_commit]).map_err(ServerGitError::Git)?;

    if analysis.0.is_up_to_date() {
        progress_cb("仓库已是最新", 1, 1);
        return Ok(());
    }
    if analysis.0.is_fast_forward() {
        progress_cb("正在更新本地代码...", 0, 0);
        let mut reference = repo.find_reference("refs/heads/main").map_err(ServerGitError::Git)?;
        reference.set_target(fetch_commit.id(), "Fast forward").map_err(ServerGitError::Git)?;
        repo.checkout_head(Some(git2::build::CheckoutBuilder::default().force()))
            .map_err(ServerGitError::Git)?;
        progress_cb("更新完成", 1, 1);
    }
    Ok(())
}

// ── 服务器状态检测 ──

#[derive(Debug, Clone, Serialize)]
pub struct ServerStatus {
    pub online: bool,
    pub players: Option<i32>,
    pub max_players: Option<i32>,
    pub version: Option<String>,
    pub description: Option<String>,
    pub ping_ms: Option<u64>,
}

/// Minecraft Server List Ping（简化版，仅取 version/players/description）
pub fn check_server_status(address: &str) -> ServerStatus {
    let addr = if address.contains(':') {
        address.to_string()
    } else {
        format!("{}:25565", address)
    };

    let start = std::time::Instant::now();
    match TcpStream::connect_timeout(
        &addr.parse().unwrap_or_else(|_| "127.0.0.1:25565".parse().unwrap()),
        Duration::from_secs(5),
    ) {
        Ok(mut stream) => {
            stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
            stream.set_write_timeout(Some(Duration::from_secs(5))).ok();

            // 发送 Server List Ping 握手包
            let host = addr.split(':').next().unwrap_or("localhost").to_string();
            let port: u16 = addr.split(':').nth(1).and_then(|p| p.parse().ok()).unwrap_or(25565);
            let mut handshake = build_handshake_packet(&host, port);
            let mut request = vec![0x01, 0x00]; // length 1, packet id 0x00 (status request)
            handshake.append(&mut request);

            if stream.write_all(&handshake).is_err() {
                return ServerStatus { online: false, players: None, max_players: None, version: None, description: None, ping_ms: None };
            }

            let mut buf = [0u8; 4096];
            let size = stream.read(&mut buf).unwrap_or(0);
            let ping_ms = Some(start.elapsed().as_millis() as u64);

            if size < 5 {
                return ServerStatus { online: true, players: None, max_players: None, version: None, description: None, ping_ms };
            }

            // 跳过 varint 长度和 packet id
            let payload_start = skip_varint(&buf);
            // buf[payload_start] = 0x00 (packet id), then varint string length + JSON
            if payload_start + 1 >= size {
                return ServerStatus { online: true, players: None, max_players: None, version: None, description: None, ping_ms };
            }
            let json_start = skip_varint(&buf[payload_start + 1..]) + payload_start + 1;
            if json_start >= size {
                return ServerStatus { online: true, players: None, max_players: None, version: None, description: None, ping_ms };
            }

            let json_str = String::from_utf8_lossy(&buf[json_start..size]).to_string();
            let json_str = json_str.trim_end_matches('\0').trim();

            if let Ok(v) = serde_json::from_str::<serde_json::Value>(json_str) {
                let version = v.get("version").and_then(|v| v.get("name")).and_then(|n| n.as_str()).map(|s| s.to_string());
                let players_obj = v.get("players");
                let players = players_obj.and_then(|p| p.get("online")).and_then(|o| o.as_i64()).map(|n| n as i32);
                let max_players = players_obj.and_then(|p| p.get("max")).and_then(|o| o.as_i64()).map(|n| n as i32);
                let description = v.get("description")
                    .and_then(|d| {
                        if let Some(s) = d.as_str() { Some(s.to_string()) }
                        else if let Some(obj) = d.as_object() {
                            extract_text(obj)
                        } else { None }
                    });
                ServerStatus { online: true, players, max_players, version, description, ping_ms }
            } else {
                ServerStatus { online: true, players: None, max_players: None, version: None, description: None, ping_ms }
            }
        }
        Err(_) => ServerStatus { online: false, players: None, max_players: None, version: None, description: None, ping_ms: None },
    }
}

fn build_handshake_packet(host: &str, port: u16) -> Vec<u8> {
    let mut data = Vec::new();
    // Packet ID: 0x00 (handshake)
    write_varint(&mut data, 0x00);
    // Protocol version: -1 (for status ping)
    write_varint(&mut data, -1_i32);
    // Server address (string)
    let host_bytes = host.as_bytes();
    write_varint(&mut data, host_bytes.len() as i32);
    data.extend_from_slice(host_bytes);
    // Server port
    data.push((port >> 8) as u8);
    data.push((port & 0xFF) as u8);
    // Next state: 1 (status)
    write_varint(&mut data, 1);
    // Prepend length
    let mut packet = Vec::new();
    write_varint(&mut packet, data.len() as i32);
    packet.append(&mut data);
    packet
}

fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut val = value as u32;
    loop {
        let mut temp = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            temp |= 0x80;
        }
        buf.push(temp);
        if val == 0 {
            break;
        }
    }
}

fn skip_varint(buf: &[u8]) -> usize {
    let mut i = 0;
    while i < buf.len() && (buf[i] & 0x80) != 0 {
        i += 1;
    }
    (i + 1).min(buf.len())
}

fn extract_text(obj: &serde_json::Map<String, serde_json::Value>) -> Option<String> {
    if let Some(text) = obj.get("text") {
        if let Some(s) = text.as_str() {
            return Some(s.to_string());
        }
    }
    // 递归处理 extra
    if let Some(extra) = obj.get("extra") {
        if let Some(arr) = extra.as_array() {
            let texts: Vec<String> = arr.iter().filter_map(|v| {
                if let Some(s) = v.as_str() { Some(s.to_string()) }
                else if let Some(o) = v.as_object() { extract_text(o) }
                else { None }
            }).collect();
            if !texts.is_empty() {
                return Some(texts.join(""));
            }
        }
    }
    None
}
