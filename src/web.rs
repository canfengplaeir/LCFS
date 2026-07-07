use crate::auth::{delete_user, get_all_users, init_users, logout, offline_login, validate_token, yggdrasil_login, User};
use crate::config::{load_config, Config};
use crate::download::{cancel_download, download_game_with_progress, get_progress, get_repo_info, RepoInfo};
use crate::launch::{get_game_logs, get_system_info, launch_game_with_options, LaunchOptions, SystemInfo};
use crate::server::{self, Server, ServerGitStatus, ServerStatus};
use axum::{
    body::Body,
    extract::{Json, Path, State},
    http::{header, StatusCode, Uri},
    response::{IntoResponse, Response, Sse},
    routing::{delete, get, post},
    Router,
};
use futures::stream::{self, Stream};
use rust_embed::Embed;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::sync::RwLock;
use tokio::net::TcpListener;

#[derive(Embed)]
#[folder = "web/"]
struct WebAssets;

pub async fn start_server(config: Config) {
    init_users();
    server::init_servers();
    
    let config = Arc::new(RwLock::new(config));
    
    let app = Router::new()
        .route("/api/auth/offline", post(offline_auth_handler))
        .route("/api/auth/thirdparty", post(thirdparty_auth_handler))
        .route("/api/auth/validate", post(validate_token_handler))
        .route("/api/auth/logout", post(logout_handler))
        .route("/api/auth/switch", post(switch_user_handler))
        .route("/api/auth/users", get(get_users_handler))
        .route("/api/auth/users/:user_id", delete(delete_user_handler))
        .route("/api/download", post(download_handler))
        .route("/api/download/cancel", post(cancel_download_handler))
        .route("/api/download/status", get(download_status_handler))
        .route("/api/download/progress", get(download_progress_handler))
        .route("/api/launch", post(launch_handler))
        .route("/api/launch/logs", get(get_logs_handler))
        .route("/api/launch/system", get(get_system_info_handler))
        .route("/api/config", get(get_config_handler))
        .route("/api/config", post(update_config_handler))
        // 服务器管理
        .route("/api/servers", get(list_servers_handler).post(add_server_handler))
        .route("/api/servers/export", get(export_servers_handler))
        .route("/api/servers/import", post(import_servers_handler))
        .route("/api/servers/:server_id", get(get_server_handler).put(update_server_handler).delete(delete_server_handler))
        .route("/api/servers/:server_id/clone", post(clone_server_handler))
        .route("/api/servers/:server_id/pull", post(pull_server_handler))
        .route("/api/servers/:server_id/status", get(server_status_handler))
        .route("/api/servers/:server_id/git-status", get(server_git_status_handler))
        .fallback(serve_static_file)
        .with_state(config);
    
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], load_config().web_port));
    
    let listener = TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app.into_make_service())
        .await
        .unwrap();
}

async fn serve_static_file(uri: Uri) -> impl IntoResponse {
    let mut path = uri.path().trim_start_matches('/').to_string();
    if path.is_empty() {
        path = "index.html".to_string();
    }
    
    match WebAssets::get(&path) {
        Some(content) => {
            let mime = mime_guess::from_path(&path).first_or_octet_stream();
            Response::builder()
                .header(header::CONTENT_TYPE, mime.as_ref())
                .body(Body::from(content.data))
                .unwrap()
        }
        None => {
            // 如果找不到文件，返回 index.html（支持 SPA 路由）
            match WebAssets::get("index.html") {
                Some(content) => Response::builder()
                    .header(header::CONTENT_TYPE, "text/html")
                    .body(Body::from(content.data))
                    .unwrap(),
                None => StatusCode::NOT_FOUND.into_response(),
            }
        }
    }
}

#[derive(Debug, Deserialize)]
struct OfflineLoginRequest {
    username: String,
}

#[derive(Debug, Serialize)]
struct LoginResponse {
    success: bool,
    user: Option<User>,
    message: String,
}

async fn offline_auth_handler(Json(req): Json<OfflineLoginRequest>) -> Json<LoginResponse> {
    if req.username.is_empty() {
        return Json(LoginResponse {
            success: false,
            user: None,
            message: "Username cannot be empty".to_string(),
        });
    }
    
    let user = offline_login(&req.username);
    Json(LoginResponse {
        success: true,
        user: Some(user),
        message: "Login successful".to_string(),
    })
}

#[derive(Debug, Deserialize)]
struct ThirdPartyLoginRequest {
    username: String,
    password: String,
    auth_server: String,
}

async fn thirdparty_auth_handler(Json(req): Json<ThirdPartyLoginRequest>) -> Json<LoginResponse> {
    if req.username.is_empty() || req.password.is_empty() {
        return Json(LoginResponse {
            success: false,
            user: None,
            message: "Username and password are required".to_string(),
        });
    }
    
    if req.auth_server.is_empty() {
        return Json(LoginResponse {
            success: false,
            user: None,
            message: "Auth server URL is required".to_string(),
        });
    }
    
    let auth_server_url = if req.auth_server.starts_with("http") {
        req.auth_server
    } else {
        format!("https://{}/api/yggdrasil", req.auth_server)
    };
    
    let (username, password, auth_server_url) = (req.username, req.password, auth_server_url);
    
    match tokio::task::spawn_blocking(move || {
        yggdrasil_login(&username, &password, &auth_server_url)
    }).await {
        Ok(Ok(user)) => Json(LoginResponse {
            success: true,
            user: Some(user),
            message: "Login successful".to_string(),
        }),
        Ok(Err(e)) => Json(LoginResponse {
            success: false,
            user: None,
            message: format!("Login failed: {}", e),
        }),
        Err(e) => Json(LoginResponse {
            success: false,
            user: None,
            message: format!("Task error: {}", e),
        }),
    }
}

#[derive(Debug, Deserialize)]
struct ValidateTokenRequest {
    token: String,
}

async fn validate_token_handler(Json(req): Json<ValidateTokenRequest>) -> Json<LoginResponse> {
    if let Some(user) = validate_token(&req.token) {
        Json(LoginResponse {
            success: true,
            user: Some(user),
            message: "Token valid".to_string(),
        })
    } else {
        Json(LoginResponse {
            success: false,
            user: None,
            message: "Invalid token".to_string(),
        })
    }
}

#[derive(Debug, Deserialize)]
struct DownloadRequest {
    repo_url: Option<String>,
}

#[derive(Debug, Serialize)]
struct DownloadResponse {
    success: bool,
    message: String,
    repo_info: Option<RepoInfo>,
}

async fn download_status_handler(State(config): State<Arc<RwLock<Config>>>) -> Json<DownloadResponse> {
    let config = config.read().unwrap();
    match get_repo_info(&config.game_dir) {
        Ok(repo_info) => Json(DownloadResponse {
            success: true,
            message: "Repository found".to_string(),
            repo_info: Some(repo_info),
        }),
        Err(e) => Json(DownloadResponse {
            success: false,
            message: format!("Repository not found: {}", e),
            repo_info: None,
        }),
    }
}

async fn download_progress_handler(State(_config): State<Arc<RwLock<Config>>>) -> Sse<impl Stream<Item = Result<axum::response::sse::Event, axum::Error>>> {
    let stream = stream::unfold(true, |_| async {
        loop {
            let progress = get_progress();
            if let Some(p) = progress {
                let json = serde_json::to_string(&p).unwrap();
                return Some((
                    Ok(axum::response::sse::Event::default().data(json)),
                    true,
                ));
            }
            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        }
    });
    
    Sse::new(stream).keep_alive(axum::response::sse::KeepAlive::default())
}

async fn cancel_download_handler(State(_config): State<Arc<RwLock<Config>>>) -> Json<DownloadResponse> {
    cancel_download();
    Json(DownloadResponse {
        success: true,
        message: "Download cancelled".to_string(),
        repo_info: None,
    })
}

async fn download_handler(State(config): State<Arc<RwLock<Config>>>, Json(req): Json<DownloadRequest>) -> Json<DownloadResponse> {
    let game_dir = {
        let config = config.read().unwrap();
        config.game_dir.clone()
    };
    
    let download_config = {
        let config = config.read().unwrap();
        let mut dc = config.clone();
        if let Some(repo_url) = req.repo_url {
            dc.git_repo_url = repo_url;
        }
        dc
    };
    
    match tokio::task::spawn_blocking(move || {
        download_game_with_progress(&download_config)
    }).await {
        Ok(Ok(_)) => {
            let repo_info = get_repo_info(&game_dir).ok();
            Json(DownloadResponse {
                success: true,
                message: "Download completed".to_string(),
                repo_info,
            })
        }
        Ok(Err(e)) => Json(DownloadResponse {
            success: false,
            message: format!("Download failed: {}", e),
            repo_info: None,
        }),
        Err(e) => Json(DownloadResponse {
            success: false,
            message: format!("Task failed: {}", e),
            repo_info: None,
        }),
    }
}

#[derive(Debug, Deserialize)]
struct LaunchRequest {
    token: String,
    max_memory: Option<String>,
    min_memory: Option<String>,
    fullscreen: Option<bool>,
    server_id: Option<String>,
    server_address: Option<String>,
}

#[derive(Debug, Serialize)]
struct LaunchResponse {
    success: bool,
    message: String,
}

async fn launch_handler(State(config): State<Arc<RwLock<Config>>>, Json(req): Json<LaunchRequest>) -> Json<LaunchResponse> {
    let user = match validate_token(&req.token) {
        Some(u) => u,
        None => {
            return Json(LaunchResponse {
                success: false,
                message: "Invalid token".to_string(),
            });
        }
    };
    
    let config = config.read().unwrap();
    
    // 如果指定了 server_id，使用该服务器对应的游戏目录
    let game_dir = if let Some(ref sid) = req.server_id {
        let dir = server::server_game_dir(sid);
        if dir.join(".git").exists() {
            Some(dir)
        } else {
            None
        }
    } else {
        None
    };
    
    // 获取服务器地址：优先使用请求里的，其次从 server 记录读取
    let server_address = req.server_address.or_else(|| {
        req.server_id.as_ref().and_then(|sid| {
            server::get_server(sid).map(|s| s.server_address)
        })
    });
    
    let options = LaunchOptions {
        max_memory: req.max_memory,
        min_memory: req.min_memory,
        fullscreen: req.fullscreen.unwrap_or(false),
        game_dir,
        server_address,
        ..LaunchOptions::default()
    };
    
    match launch_game_with_options(&config, &user, options) {
        Ok(_) => Json(LaunchResponse {
            success: true,
            message: "Game launched successfully".to_string(),
        }),
        Err(e) => Json(LaunchResponse {
            success: false,
            message: format!("Failed to launch game: {}", e),
        }),
    }
}

async fn get_config_handler(State(config): State<Arc<RwLock<Config>>>) -> Json<Config> {
    let config = config.read().unwrap();
    Json(config.clone())
}

#[derive(Debug, Deserialize)]
struct ConfigUpdate {
    max_memory: Option<String>,
    min_memory: Option<String>,
    git_repo_url: Option<String>,
    java_path: Option<String>,
}

async fn update_config_handler(State(config): State<Arc<RwLock<Config>>>, Json(req): Json<ConfigUpdate>) -> Json<DownloadResponse> {
    let mut config = config.write().unwrap();
    let mut updated = config.clone();
    
    if let Some(max_memory) = req.max_memory {
        updated.max_memory = max_memory;
    }
    if let Some(min_memory) = req.min_memory {
        updated.min_memory = min_memory;
    }
    if let Some(git_repo_url) = req.git_repo_url {
        updated.git_repo_url = git_repo_url;
    }
    if let Some(java_path) = req.java_path {
        updated.java_path = Some(std::path::PathBuf::from(java_path));
    }
    
    let config_path = std::env::current_dir().unwrap().join("data").join("config").join("config.json");
    
    if let Ok(json) = serde_json::to_string_pretty(&updated) {
        if std::fs::write(&config_path, json).is_ok() {
            *config = updated;
            return Json(DownloadResponse {
                success: true,
                message: "Config updated".to_string(),
                repo_info: None,
            });
        }
    }
    
    Json(DownloadResponse {
        success: false,
        message: "Failed to update config".to_string(),
        repo_info: None,
    })
}

#[derive(Debug, Deserialize)]
struct LogoutRequest {
    token: String,
}

async fn logout_handler(Json(req): Json<LogoutRequest>) -> Json<LoginResponse> {
    if let Some(user) = validate_token(&req.token) {
        logout(&user);
        Json(LoginResponse {
            success: true,
            user: None,
            message: "Logout successful".to_string(),
        })
    } else {
        Json(LoginResponse {
            success: false,
            user: None,
            message: "Invalid token".to_string(),
        })
    }
}

async fn get_users_handler(State(_config): State<Arc<RwLock<Config>>>) -> Json<Vec<User>> {
    Json(get_all_users())
}

#[derive(Debug, Deserialize)]
struct SwitchUserRequest {
    user_id: String,
}

async fn switch_user_handler(Json(req): Json<SwitchUserRequest>) -> Json<LoginResponse> {
    use crate::auth::get_user;
    
    if let Some(user) = get_user(&req.user_id) {
        Json(LoginResponse {
            success: true,
            user: Some(user),
            message: "User switched".to_string(),
        })
    } else {
        Json(LoginResponse {
            success: false,
            user: None,
            message: "User not found".to_string(),
        })
    }
}

async fn delete_user_handler(
    State(_config): State<Arc<RwLock<Config>>>,
    Path(user_id): Path<String>,
) -> Json<LoginResponse> {
    if delete_user(&user_id) {
        Json(LoginResponse {
            success: true,
            user: None,
            message: "User deleted".to_string(),
        })
    } else {
        Json(LoginResponse {
            success: false,
            user: None,
            message: "User not found".to_string(),
        })
    }
}

async fn get_logs_handler(State(config): State<Arc<RwLock<Config>>>) -> Json<Vec<String>> {
    let config = config.read().unwrap();
    Json(get_game_logs(&config.game_dir))
}

async fn get_system_info_handler(State(config): State<Arc<RwLock<Config>>>) -> Json<SystemInfo> {
    let config = config.read().unwrap();
    Json(get_system_info(&config))
}

// ── 服务器管理 handlers ──

#[derive(Debug, Deserialize)]
struct AddServerRequest {
    name: String,
    server_address: String,
    git_url: String,
    qq_group: Option<String>,
    description: Option<String>,
}

async fn list_servers_handler(State(_config): State<Arc<RwLock<Config>>>) -> Json<Vec<Server>> {
    Json(server::list_servers())
}

async fn get_server_handler(State(_config): State<Arc<RwLock<Config>>>, Path(server_id): Path<String>) -> Json<Option<Server>> {
    Json(server::get_server(&server_id))
}

async fn add_server_handler(State(_config): State<Arc<RwLock<Config>>>, Json(req): Json<AddServerRequest>) -> Json<ServerStatusResponse> {
    let now = chrono::Utc::now().timestamp() as u64;
    let s = Server {
        id: crate::utils::generate_uuid(),
        name: req.name,
        server_address: req.server_address,
        git_url: req.git_url,
        qq_group: req.qq_group,
        description: req.description,
        created_at: now,
        updated_at: now,
    };
    server::add_server(s);
    Json(ServerStatusResponse { success: true, message: "服务器已添加".to_string() })
}

#[derive(Debug, Serialize)]
struct ServerStatusResponse {
    success: bool,
    message: String,
}

async fn update_server_handler(State(_config): State<Arc<RwLock<Config>>>, Path(server_id): Path<String>, Json(req): Json<AddServerRequest>) -> Json<ServerStatusResponse> {
    let now = chrono::Utc::now().timestamp() as u64;
    let updated = Server {
        id: server_id.clone(),
        name: req.name,
        server_address: req.server_address,
        git_url: req.git_url,
        qq_group: req.qq_group,
        description: req.description,
        created_at: 0, // 会被 update_server 保留原来的
        updated_at: now,
    };
    match server::update_server(&server_id, updated) {
        Some(_) => Json(ServerStatusResponse { success: true, message: "服务器已更新".to_string() }),
        None => Json(ServerStatusResponse { success: false, message: "服务器不存在".to_string() }),
    }
}

async fn delete_server_handler(State(_config): State<Arc<RwLock<Config>>>, Path(server_id): Path<String>) -> Json<ServerStatusResponse> {
    if server::delete_server(&server_id) {
        // 异步清理服务器文件目录，避免阻塞 tokio worker
        let sid = server_id.clone();
        tokio::task::spawn_blocking(move || {
            server::remove_server_dir(&sid);
        });
        Json(ServerStatusResponse { success: true, message: "服务器已删除".to_string() })
    } else {
        Json(ServerStatusResponse { success: false, message: "服务器不存在".to_string() })
    }
}

async fn export_servers_handler(State(_config): State<Arc<RwLock<Config>>>) -> impl IntoResponse {
    let json = server::export_servers();
    Response::builder()
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_DISPOSITION, "attachment; filename=lcfs_servers.json")
        .body(Body::from(json))
        .unwrap()
}

#[derive(Debug, Deserialize)]
struct ImportServersRequest {
    data: String,
}

async fn import_servers_handler(State(_config): State<Arc<RwLock<Config>>>, Json(req): Json<ImportServersRequest>) -> Json<ServerStatusResponse> {
    match server::import_servers(&req.data) {
        Ok(servers) => Json(ServerStatusResponse {
            success: true,
            message: format!("成功导入 {} 个服务器", servers.len()),
        }),
        Err(e) => Json(ServerStatusResponse {
            success: false,
            message: format!("导入失败: {}", e),
        }),
    }
}

async fn clone_server_handler(State(_config): State<Arc<RwLock<Config>>>, Path(server_id): Path<String>) -> Json<ServerStatusResponse> {
    let result = tokio::task::spawn_blocking(move || {
        server::clone_server(&server_id, |_msg, _d, _t| {})
    }).await;

    match result {
        Ok(Ok(_)) => Json(ServerStatusResponse { success: true, message: "克隆完成".to_string() }),
        Ok(Err(e)) => Json(ServerStatusResponse { success: false, message: format!("克隆失败: {}", e) }),
        Err(e) => Json(ServerStatusResponse { success: false, message: format!("任务失败: {}", e) }),
    }
}

async fn pull_server_handler(State(_config): State<Arc<RwLock<Config>>>, Path(server_id): Path<String>) -> Json<ServerStatusResponse> {
    let result = tokio::task::spawn_blocking(move || {
        server::pull_server(&server_id, |_msg, _d, _t| {})
    }).await;

    match result {
        Ok(Ok(_)) => Json(ServerStatusResponse { success: true, message: "更新完成".to_string() }),
        Ok(Err(e)) => Json(ServerStatusResponse { success: false, message: format!("更新失败: {}", e) }),
        Err(e) => Json(ServerStatusResponse { success: false, message: format!("任务失败: {}", e) }),
    }
}

async fn server_status_handler(State(_config): State<Arc<RwLock<Config>>>, Path(server_id): Path<String>) -> Json<Option<ServerStatus>> {
    if let Some(s) = server::get_server(&server_id) {
        let addr = s.server_address.clone();
        let status = tokio::task::spawn_blocking(move || {
            server::check_server_status(&addr)
        }).await.unwrap_or(ServerStatus { online: false, players: None, max_players: None, version: None, description: None, ping_ms: None });
        Json(Some(status))
    } else {
        Json(None)
    }
}

async fn server_git_status_handler(State(_config): State<Arc<RwLock<Config>>>, Path(server_id): Path<String>) -> Json<ServerGitStatus> {
    Json(server::get_git_status(&server_id))
}
