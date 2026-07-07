use crate::auth::User;
use crate::config::Config;
use serde::Serialize;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::mpsc;

use std::thread;
use std::path::Path;

pub struct LaunchOptions {
    pub max_memory: Option<String>,
    pub min_memory: Option<String>,
    pub java_path: Option<String>,
    pub game_dir: Option<std::path::PathBuf>,
    pub extra_args: Vec<String>,
    pub no_gui: bool,
    pub fullscreen: bool,
    /// 服务器地址（IP:Port），启动后自动加入
    pub server_address: Option<String>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            max_memory: None,
            min_memory: None,
            java_path: None,
            game_dir: None,
            extra_args: Vec::new(),
            no_gui: false,
            fullscreen: false,
            server_address: None,
        }
    }
}

pub struct GameProcess {
    pub child: std::process::Child,
    pub log_rx: mpsc::Receiver<String>,
    pub process_id: u32,
}

pub fn launch_game(config: &Config, user: &User) -> Result<std::process::Child, LaunchError> {
    let java_path = config.find_java().ok_or(LaunchError::JavaNotFound)?;
    let game_dir = &config.game_dir;
    
    let classpath = build_classpath(game_dir)?;
    
    let args = build_launch_args(config, user, &classpath, &LaunchOptions::default());
    
    let mut cmd = Command::new(&java_path);
    cmd.args(&args)
       .current_dir(game_dir);
    
    let child = cmd.spawn().map_err(LaunchError::Spawn)?;
    Ok(child)
}

pub fn launch_game_with_options(
    config: &Config,
    user: &User,
    options: LaunchOptions,
) -> Result<GameProcess, LaunchError> {
    let java_path = if let Some(ref path) = options.java_path {
        std::path::PathBuf::from(path)
    } else {
        config.find_java().ok_or(LaunchError::JavaNotFound)?
    };
    
    let game_dir = options.game_dir.as_ref().unwrap_or(&config.game_dir);
    
    let classpath = build_classpath(game_dir)?;
    
    let args = build_launch_args(config, user, &classpath, &options);
    
    let mut cmd = Command::new(&java_path);
    cmd.args(&args)
       .current_dir(game_dir)
       .stdout(Stdio::piped())
       .stderr(Stdio::piped());
    
    let mut child = cmd.spawn().map_err(LaunchError::Spawn)?;
    let process_id = child.id();
    
    let (log_tx, log_rx) = mpsc::channel();
    
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    
    let tx_clone = log_tx.clone();
    thread::spawn(move || {
        let reader = BufReader::new(stdout);
        for line in reader.lines().flatten() {
            let _ = tx_clone.send(line);
        }
    });
    
    thread::spawn(move || {
        let reader = BufReader::new(stderr);
        for line in reader.lines().flatten() {
            let _ = log_tx.send(format!("[ERR] {}", line));
        }
    });
    
    Ok(GameProcess {
        child,
        log_rx,
        process_id,
    })
}

fn build_classpath(game_dir: &Path) -> Result<String, LaunchError> {
    let mut jars = Vec::new();
    
    if let Ok(entries) = std::fs::read_dir(game_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().map(|e| e == "jar").unwrap_or(false) {
                jars.push(path.to_string_lossy().to_string());
            }
        }
    }
    
    if let Ok(entries) = std::fs::read_dir(game_dir.join("libraries")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_jars(&path, &mut jars);
            }
        }
    }
    
    if jars.is_empty() {
        return Err(LaunchError::EmptyClasspath);
    }
    
    // Windows 使用分号作为 classpath 分隔符
    Ok(jars.join(";"))
}

fn collect_jars(dir: &Path, jars: &mut Vec<String>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_jars(&path, jars);
            } else if path.extension().map(|e| e == "jar").unwrap_or(false) {
                jars.push(path.to_string_lossy().to_string());
            }
        }
    }
}

fn build_launch_args(config: &Config, user: &User, classpath: &str, options: &LaunchOptions) -> Vec<String> {
    let mut args = Vec::new();
    
    // JVM 内存参数
    args.push(format!("-Xmx{}", options.max_memory.as_deref().unwrap_or(&config.max_memory)));
    args.push(format!("-Xms{}", options.min_memory.as_deref().unwrap_or(&config.min_memory)));
    
    // JVM 优化参数
    args.push("-XX:+UseG1GC".to_string());
    args.push("-XX:+ParallelRefProcEnabled".to_string());
    args.push("-XX:MaxGCPauseMillis=200".to_string());
    args.push("-XX:+UnlockExperimentalVMOptions".to_string());
    args.push("-XX:+DisableExplicitGC".to_string());
    args.push("-XX:+AlwaysPreTouch".to_string());
    args.push("-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump".to_string());
    args.push("-XX:-OmitStackTraceInFastThrow".to_string());
    
    // Forge/FML 兼容参数
    args.push("-Dfml.ignorePatchDiscrepancies=true".to_string());
    args.push("-Dfml.ignoreInvalidMinecraftCertificates=true".to_string());
    args.push("-Djava.net.preferIPv4Stack=true".to_string());
    
    // 启动器信息
    args.push("-Dminecraft.launcher.brand=lcfs".to_string());
    args.push("-Dminecraft.launcher.version=0.1.0".to_string());
    
    // Classpath
    args.push("-cp".to_string());
    args.push(classpath.to_string());
    
    // 主类
    args.push("net.minecraft.client.main.Main".to_string());
    
    // Minecraft 参数
    args.push("--version".to_string());
    args.push("LCFS-0.1.0".to_string());
    
    args.push("--gameDir".to_string());
    args.push(config.game_dir.to_string_lossy().to_string());
    
    args.push("--assetsDir".to_string());
    args.push(config.assets_dir.to_string_lossy().to_string());
    
    args.push("--assetIndex".to_string());
    args.push("legacy".to_string());
    
    args.push("--uuid".to_string());
    args.push(user.id.clone());
    
    args.push("--username".to_string());
    args.push(user.name.clone());
    
    args.push("--userType".to_string());
    args.push("mojang".to_string());
    
    // 第三方登录需要 accessToken
    if user.login_type == crate::auth::LoginType::ThirdParty {
        args.push("--accessToken".to_string());
        args.push(user.access_token.clone());
    }
    
    // 无 GUI 模式
    if options.no_gui {
        args.push("--nogui".to_string());
    }
    
    // 全屏模式
    if options.fullscreen {
        args.push("--fullscreen".to_string());
    }
    
    // 自动加入服务器
    if let Some(ref addr) = options.server_address {
        let (host, port) = if let Some((h, p)) = addr.split_once(':') {
            (h, p)
        } else {
            (addr.as_str(), "25565")
        };
        args.push("--server".to_string());
        args.push(host.to_string());
        args.push("--port".to_string());
        args.push(port.to_string());
    }
    
    // 额外参数
    args.extend(options.extra_args.clone());
    
    args
}

pub fn get_game_logs(game_dir: &Path) -> Vec<String> {
    let log_file = game_dir.join("logs").join("latest.log");
    if !log_file.exists() {
        return Vec::new();
    }
    
    if let Ok(content) = std::fs::read_to_string(&log_file) {
        // 读取最后200行而非前100行，这样可以看到最新的日志
        let lines: Vec<&str> = content.lines().collect();
        let start = if lines.len() > 200 { lines.len() - 200 } else { 0 };
        lines[start..].iter().map(|s| s.to_string()).collect()
    } else {
        Vec::new()
    }
}

pub fn get_available_versions(game_dir: &Path) -> Vec<String> {
    let mut versions = Vec::new();
    
    if let Ok(entries) = std::fs::read_dir(game_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    versions.push(name.to_string());
                }
            }
        }
    }
    
    versions
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemInfo {
    pub java_version: Option<String>,
    pub java_path: Option<String>,
    pub os_name: String,
    pub os_version: String,
    pub arch: String,
    pub available_memory: u64,
}

pub fn get_system_info(config: &Config) -> SystemInfo {
    let java_version = if let Some(java_path) = config.find_java() {
        match std::process::Command::new(&java_path)
            .arg("-version")
            .stderr(Stdio::piped())
            .output()
        {
            Ok(output) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                stderr.lines().next().map(|s| s.to_string())
            }
            Err(_) => None,
        }
    } else {
        None
    };
    
    let java_path = config.find_java().map(|p| p.to_string_lossy().to_string());
    
    SystemInfo {
        java_version,
        java_path,
        os_name: std::env::consts::OS.to_string(),
        os_version: get_os_version(),
        arch: std::env::consts::ARCH.to_string(),
        available_memory: get_available_memory(),
    }
}

fn get_os_version() -> String {
    if let Ok(output) = std::process::Command::new("ver").output() {
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    } else {
        "unknown".to_string()
    }
}

fn get_available_memory() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    
    if unsafe { GlobalMemoryStatusEx(&mut status) }.is_ok() {
        status.ullAvailPhys
    } else {
        0
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("Java not found")]
    JavaNotFound,
    #[error("Failed to spawn process: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("Classpath is empty")]
    EmptyClasspath,
    #[error("Game directory not found")]
    GameDirNotFound,
}