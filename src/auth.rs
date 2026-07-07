use crate::utils::generate_uuid;
use base64::Engine;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::RwLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub name: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub login_type: LoginType,
    pub expires_at: Option<u64>,
    pub auth_server_url: Option<String>,
    pub client_token: Option<String>,
    /// 第三方登录角色皮肤贴图 URL（从 Yggdrasil session 服务器解析得到），离线用户为 None
    pub skin_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum LoginType {
    Offline,
    ThirdParty,
}

static USERS: LazyLock<RwLock<HashMap<String, User>>> = LazyLock::new(|| RwLock::new(HashMap::new()));
static USERS_FILE: LazyLock<PathBuf> = LazyLock::new(|| {
    std::env::current_dir().unwrap().join("data").join("config").join("users.json")
});

pub fn offline_login(username: &str) -> User {
    // 检查是否已存在相同用户名+离线登录的账户
    {
        let users = USERS.read().unwrap();
        if let Some(existing) = users.values().find(|u| u.name == username && u.login_type == LoginType::Offline) {
            return existing.clone();
        }
    }
    
    let user = User {
        id: generate_uuid(),
        name: username.to_string(),
        access_token: generate_uuid(),
        refresh_token: None,
        login_type: LoginType::Offline,
        expires_at: None,
        auth_server_url: None,
        client_token: None,
        skin_url: None,
    };
    USERS.write().unwrap().insert(user.id.clone(), user.clone());
    save_users();
    user
}

pub fn yggdrasil_login(username: &str, password: &str, auth_server_url: &str) -> Result<User, AuthError> {
    let client_token = generate_uuid();
    
    let payload = serde_json::json!({
        "agent": {
            "name": "Minecraft",
            "version": 1
        },
        "username": username,
        "password": password,
        "clientToken": client_token,
        "requestUser": true
    });
    
    // authlib-injector 标准路径：/authserver/authenticate
    let auth_url = format!("{}/authserver/authenticate", auth_server_url);
    let resp = reqwest::blocking::Client::new()
        .post(&auth_url)
        .header("Content-Type", "application/json; charset=utf-8")
        .json(&payload)
        .send()?;
    
    let status = resp.status();
    if status.as_u16() >= 400 {
        let body = resp.text()?;
        if let Ok(err) = serde_json::from_str::<YggdrasilErrorResponse>(&body) {
            return Err(AuthError::Yggdrasil(err.error, err.errorMessage));
        }
        return Err(AuthError::Failed);
    }
    
    let body = resp.text()?;
    let auth: YggdrasilAuthResponse = serde_json::from_str(&body)?;
    
    let selected_profile = auth.selectedProfile
        .or_else(|| auth.availableProfiles.into_iter().next())
        .ok_or(AuthError::NoProfiles)?;
    
    let expires_at = Some(Utc::now().timestamp() as u64 + 3600 * 24 * 7);
    let profile_id = selected_profile.id.clone();

    let user = User {
        id: profile_id.clone(),
        name: selected_profile.name,
        access_token: auth.accessToken,
        refresh_token: Some(client_token.clone()),
        login_type: LoginType::ThirdParty,
        expires_at,
        auth_server_url: Some(auth_server_url.to_string()),
        client_token: Some(client_token),
        skin_url: fetch_skin_url(auth_server_url, &profile_id),
    };

    // 如果已有相同 id 的用户，更新而非重复添加
    USERS.write().unwrap().insert(user.id.clone(), user.clone());
    save_users();
    Ok(user)
}

pub fn yggdrasil_refresh(access_token: &str, client_token: &str, auth_server_url: &str) -> Result<User, AuthError> {
    let payload = serde_json::json!({
        "accessToken": access_token,
        "clientToken": client_token,
        "requestUser": true
    });
    
    // authlib-injector 标准路径：/authserver/refresh
    let auth_url = format!("{}/authserver/refresh", auth_server_url);
    let resp = reqwest::blocking::Client::new()
        .post(&auth_url)
        .header("Content-Type", "application/json; charset=utf-8")
        .json(&payload)
        .send()?;
    
    let status = resp.status();
    if status.as_u16() >= 400 {
        let body = resp.text()?;
        if let Ok(err) = serde_json::from_str::<YggdrasilErrorResponse>(&body) {
            return Err(AuthError::Yggdrasil(err.error, err.errorMessage));
        }
        return Err(AuthError::Failed);
    }
    
    let body = resp.text()?;
    let auth: YggdrasilAuthResponse = serde_json::from_str(&body)?;
    
    let selected_profile = auth.selectedProfile
        .or_else(|| auth.availableProfiles.into_iter().next())
        .ok_or(AuthError::NoProfiles)?;
    
    let expires_at = Some(Utc::now().timestamp() as u64 + 3600 * 24 * 7);
    let profile_id = selected_profile.id.clone();

    let user = User {
        id: profile_id.clone(),
        name: selected_profile.name,
        access_token: auth.accessToken,
        refresh_token: Some(client_token.to_string()),
        login_type: LoginType::ThirdParty,
        expires_at,
        auth_server_url: Some(auth_server_url.to_string()),
        client_token: Some(client_token.to_string()),
        skin_url: fetch_skin_url(auth_server_url, &profile_id),
    };

    USERS.write().unwrap().insert(user.id.clone(), user.clone());
    save_users();
    Ok(user)
}

pub fn yggdrasil_validate(access_token: &str, client_token: &str, auth_server_url: &str) -> Result<bool, AuthError> {
    let payload = serde_json::json!({
        "accessToken": access_token,
        "clientToken": client_token
    });
    
    // authlib-injector 标准路径：/authserver/validate
    let auth_url = format!("{}/authserver/validate", auth_server_url);
    let resp = reqwest::blocking::Client::new()
        .post(&auth_url)
        .header("Content-Type", "application/json; charset=utf-8")
        .json(&payload)
        .send()?;
    
    Ok(resp.status().is_success())
}

pub fn yggdrasil_invalidate(access_token: &str, client_token: &str, auth_server_url: &str) -> Result<(), AuthError> {
    let payload = serde_json::json!({
        "accessToken": access_token,
        "clientToken": client_token
    });
    
    // authlib-injector 标准路径：/authserver/invalidate
    let auth_url = format!("{}/authserver/invalidate", auth_server_url);
    let resp = reqwest::blocking::Client::new()
        .post(&auth_url)
        .header("Content-Type", "application/json; charset=utf-8")
        .json(&payload)
        .send()?;
    
    if !resp.status().is_success() {
        let body = resp.text()?;
        if let Ok(err) = serde_json::from_str::<YggdrasilErrorResponse>(&body) {
            return Err(AuthError::Yggdrasil(err.error, err.errorMessage));
        }
    }
    
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
struct YggdrasilAuthResponse {
    accessToken: String,
    clientToken: String,
    availableProfiles: Vec<YggdrasilProfile>,
    selectedProfile: Option<YggdrasilProfile>,
    user: Option<YggdrasilUser>,
}

#[derive(Debug, Clone, Deserialize)]
struct YggdrasilProfile {
    id: String,
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct YggdrasilUser {
    id: String,
    properties: Option<Vec<YggdrasilProperty>>,
}

#[derive(Debug, Clone, Deserialize)]
struct YggdrasilProperty {
    name: String,
    value: String,
}

#[derive(Debug, Clone, Deserialize)]
struct YggdrasilErrorResponse {
    error: String,
    errorMessage: String,
    cause: Option<String>,
}

/// 通过 Yggdrasil session 服务器获取角色皮肤贴图 URL（无需鉴权，仅需角色 UUID）。
/// 解析 profile.properties 中名为 `textures` 的 base64 属性，取出 SKIN.url。
fn fetch_skin_url(auth_server_url: &str, uuid: &str) -> Option<String> {
    let base = auth_server_url.trim_end_matches('/');
    let url = format!("{}/sessionserver/session/minecraft/profile/{}", base, uuid);

    let resp = reqwest::blocking::Client::new().get(&url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: serde_json::Value = resp.json().ok()?;
    let properties = body.get("properties")?.as_array()?;

    for prop in properties {
        if prop.get("name")?.as_str()? != "textures" {
            continue;
        }
        let value = prop.get("value")?.as_str()?;
        let decoded = base64::engine::general_purpose::STANDARD.decode(value).ok()?;
        let textures: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
        if let Some(skin) = textures
            .get("textures")?
            .get("SKIN")?
            .get("url")?
            .as_str()
        {
            return Some(skin.to_string());
        }
    }
    None
}

#[derive(Debug, thiserror::Error)]
pub enum AuthError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Authentication failed")]
    Failed,
    #[error("Yggdrasil error: {0} - {1}")]
    Yggdrasil(String, String),
    #[error("No profiles available")]
    NoProfiles,
    #[error("Token expired")]
    TokenExpired,
}

pub fn get_user(id: &str) -> Option<User> {
    USERS.read().unwrap().get(id).cloned()
}

pub fn validate_token(token: &str) -> Option<User> {
    let users = USERS.read().unwrap();
    users.values().find(|u| u.access_token == token).cloned()
}

pub fn validate_and_refresh_token(token: &str) -> Option<User> {
    let users = USERS.read().unwrap();
    let user = users.values().find(|u| u.access_token == token).cloned()?;
    
    if user.login_type != LoginType::ThirdParty {
        return Some(user);
    }
    
    let now = Utc::now().timestamp() as u64;
    if let Some(expires_at) = user.expires_at {
        if now > expires_at {
            drop(users);
            if let (Some(client_token), Some(auth_server_url)) = (&user.client_token, &user.auth_server_url) {
                if let Ok(new_user) = yggdrasil_refresh(token, client_token, auth_server_url) {
                    return Some(new_user);
                }
            }
            return None;
        }
    }
    
    Some(user)
}

pub fn logout(user: &User) {
    // 仅注销第三方认证 token，不从本地数据库移除用户
    if let (Some(client_token), Some(auth_server_url)) = 
        (&user.client_token, &user.auth_server_url) {
        let _ = yggdrasil_invalidate(&user.access_token, client_token, auth_server_url);
    }
}

pub fn delete_user(user_id: &str) -> bool {
    let mut users = USERS.write().unwrap();
    let removed = users.remove(user_id).is_some();
    drop(users);
    if removed {
        save_users();
    }
    removed
}

pub fn get_all_users() -> Vec<User> {
    USERS.read().unwrap().values().cloned().collect()
}

pub fn init_users() {
    load_users();
    ensure_skins();
}

/// 启动时为已保存的第三方账户补全皮肤贴图（用于显示头像），结果写回磁盘以便离线展示。
pub fn ensure_skins() {
    // 先收集需要查询皮肤的用户（读锁），避免在写锁期间做 HTTP 请求
    let to_query: Vec<(String, String)> = {
        let users = USERS.read().unwrap();
        users.values()
            .filter(|u| u.login_type == LoginType::ThirdParty && u.skin_url.is_none())
            .filter_map(|u| u.auth_server_url.clone().map(|s| (s, u.id.clone())))
            .collect()
    };

    if to_query.is_empty() { return; }

    // 离线查询皮肤 URL（不使用锁）
    let mut updates: Vec<(String, String)> = Vec::new();
    for (server, id) in &to_query {
        if let Some(url) = fetch_skin_url(server, id) {
            updates.push((id.clone(), url));
        }
    }

    if updates.is_empty() { return; }

    // 写回结果
    {
        let mut users = USERS.write().unwrap();
        for (id, url) in &updates {
            if let Some(user) = users.get_mut(id) {
                user.skin_url = Some(url.clone());
            }
        }
    }
    save_users();
}

fn save_users() {
    let users: Vec<User> = USERS.read().unwrap().values().cloned().collect();
    
    if let Some(parent) = USERS_FILE.parent() {
        let _ = fs::create_dir_all(parent);
    }
    
    if let Ok(json) = serde_json::to_string_pretty(&users) {
        let _ = fs::write(&*USERS_FILE, json);
    }
}

fn load_users() {
    if !USERS_FILE.exists() {
        return;
    }
    
    if let Ok(content) = fs::read_to_string(&*USERS_FILE) {
        if let Ok(users) = serde_json::from_str::<Vec<User>>(&content) {
            let mut map = USERS.write().unwrap();
            for user in users {
                map.insert(user.id.clone(), user);
            }
        }
    }
}