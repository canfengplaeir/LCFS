use git2::{self, Cred, FetchOptions, ProxyOptions, Repository};
use once_cell::sync::Lazy;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::RwLock;

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgress {
    pub total: usize,
    pub downloaded: usize,
    pub status: String,
}

static DOWNLOAD_PROGRESS: Lazy<RwLock<Option<DownloadProgress>>> =
    Lazy::new(|| RwLock::new(None));

static DOWNLOAD_CANCEL: Lazy<AtomicBool> =
    Lazy::new(|| AtomicBool::new(false));

#[derive(Debug)]
pub enum DownloadError {
    Io(std::io::Error),
    Git(git2::Error),
    Cancelled,
    MergeConflict,
    InvalidUrl,
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DownloadError::Io(e) => write!(f, "IO错误: {}", e),
            DownloadError::Git(e) => write!(f, "Git错误: {}", e),
            DownloadError::Cancelled => write!(f, "下载已取消"),
            DownloadError::MergeConflict => write!(f, "合并冲突"),
            DownloadError::InvalidUrl => write!(f, "无效的URL"),
        }
    }
}

impl std::error::Error for DownloadError {}

pub fn download_game(url: &str, path: &Path) -> Result<(), DownloadError> {
    std::fs::create_dir_all(path).map_err(DownloadError::Io)?;
    Repository::clone(url, path).map_err(DownloadError::Git)?;
    Ok(())
}

pub fn download_game_with_progress(
    config: &crate::config::Config,
) -> Result<(), DownloadError> {
    let game_dir = &config.game_dir;
    
    if let Err(e) = std::fs::create_dir_all(game_dir) {
        return Err(DownloadError::Io(e));
    }
    
    let repo_url = &config.git_repo_url;
    
    DOWNLOAD_CANCEL.store(false, std::sync::atomic::Ordering::Relaxed);
    
    if game_dir.exists() && game_dir.join(".git").exists() {
        update_repository_with_progress(game_dir, repo_url)
    } else {
        clone_repository_with_progress(repo_url, game_dir)
    }
}

pub fn cancel_download() {
    DOWNLOAD_CANCEL.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_progress() -> Option<DownloadProgress> {
    DOWNLOAD_PROGRESS.read().unwrap().clone()
}

fn set_progress(status: &str, downloaded: usize, total: usize) {
    *DOWNLOAD_PROGRESS.write().unwrap() = Some(DownloadProgress {
        total,
        downloaded,
        status: status.to_string(),
    });
}

fn clear_progress() {
    *DOWNLOAD_PROGRESS.write().unwrap() = None;
}

fn clone_repository_with_progress(
    url: &str,
    path: &Path,
) -> Result<(), DownloadError> {
    set_progress("开始克隆仓库...", 0, 0);
    
    let mut callbacks = git2::RemoteCallbacks::new();
    
    callbacks.transfer_progress(|stats| {
        if DOWNLOAD_CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        
        let total = stats.total_objects();
        let downloaded = stats.received_objects();
        
        if downloaded == total {
            set_progress("下载完成，正在检出...", downloaded, total);
        } else {
            set_progress(&format!("正在下载... {}/{}", downloaded, total), downloaded, total);
        }
        true
    });
    
    callbacks.credentials(|_url, _username_from_url, _allowed_types| {
        Cred::ssh_key_from_agent("git")
            .or_else(|_| Cred::default())
    });
    
    let mut fetch_opts = FetchOptions::new();
    fetch_opts.remote_callbacks(callbacks);
    
    let mut proxy_opts = ProxyOptions::new();
    proxy_opts.auto();
    fetch_opts.proxy_options(proxy_opts);
    
    let mut builder = git2::build::RepoBuilder::new();
    builder.fetch_options(fetch_opts);
    
    if DOWNLOAD_CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(DownloadError::Cancelled);
    }
    
    builder.clone(url, path).map_err(DownloadError::Git)?;
    
    set_progress("克隆完成", 1, 1);
    std::thread::sleep(std::time::Duration::from_millis(500));
    clear_progress();
    
    Ok(())
}

fn update_repository_with_progress(
    path: &Path,
    _url: &str,
) -> Result<(), DownloadError> {
    let repo = Repository::open(path).map_err(DownloadError::Git)?;
    
    set_progress("正在检查更新...", 0, 0);
    
    let mut callbacks = git2::RemoteCallbacks::new();
    
    callbacks.transfer_progress(|stats| {
        if DOWNLOAD_CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
            return false;
        }
        
        let total = stats.total_objects();
        let downloaded = stats.received_objects();
        set_progress(&format!("正在更新... {}/{}", downloaded, total), downloaded, total);
        true
    });
    
    callbacks.credentials(|_url, _username_from_url, _allowed_types| {
        Cred::ssh_key_from_agent("git")
            .or_else(|_| Cred::default())
    });
    
    let mut fetch_opts = FetchOptions::new();
    fetch_opts.remote_callbacks(callbacks);
    
    let mut proxy_opts = ProxyOptions::new();
    proxy_opts.auto();
    fetch_opts.proxy_options(proxy_opts);
    
    if DOWNLOAD_CANCEL.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(DownloadError::Cancelled);
    }
    
    repo.find_remote("origin").map_err(DownloadError::Git)?
        .fetch(&["main"], Some(&mut fetch_opts), None).map_err(DownloadError::Git)?;
    
    let fetch_head = repo.find_reference("FETCH_HEAD").map_err(DownloadError::Git)?;
    let fetch_commit = repo.reference_to_annotated_commit(&fetch_head).map_err(DownloadError::Git)?;
    
    let analysis = repo.merge_analysis(&[&fetch_commit]).map_err(DownloadError::Git)?;
    
    if analysis.0.is_up_to_date() {
        set_progress("仓库已是最新", 1, 1);
        std::thread::sleep(std::time::Duration::from_millis(500));
        clear_progress();
        return Ok(());
    }
    
    if analysis.0.is_fast_forward() {
        set_progress("正在更新本地代码...", 0, 0);
        
        let mut reference = repo.find_reference("refs/heads/main").map_err(DownloadError::Git)?;
        reference.set_target(fetch_commit.id(), "Fast forward").map_err(DownloadError::Git)?;
        repo.checkout_head(Some(git2::build::CheckoutBuilder::default().force())).map_err(DownloadError::Git)?;
        
        set_progress("更新完成", 1, 1);
        std::thread::sleep(std::time::Duration::from_millis(500));
        clear_progress();
    } else {
        return Err(DownloadError::MergeConflict);
    }
    
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct RepoInfo {
    pub branch: String,
    pub commit: String,
    pub url: String,
}

pub fn get_repo_info(path: &Path) -> Result<RepoInfo, DownloadError> {
    let repo = Repository::open(path).map_err(DownloadError::Git)?;
    
    let head = repo.head().map_err(DownloadError::Git)?;
    let branch = head.shorthand().unwrap_or("unknown").to_string();
    let commit = head.target().unwrap().to_string();
    let url = repo.find_remote("origin").map_err(DownloadError::Git)?
        .url().unwrap_or("").to_string();
    
    Ok(RepoInfo { branch, commit, url })
}
