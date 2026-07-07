use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub game_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub versions_dir: PathBuf,
    pub natives_dir: PathBuf,
    pub java_path: Option<PathBuf>,
    pub max_memory: String,
    pub min_memory: String,
    pub git_repo_url: String,
    pub web_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        let data_dir = std::env::current_dir().unwrap().join("data");
        
        Self {
            game_dir: data_dir.join("game"),
            assets_dir: data_dir.join("assets"),
            versions_dir: data_dir.join("versions"),
            natives_dir: data_dir.join("natives"),
            java_path: None,
            max_memory: "4G".to_string(),
            min_memory: "2G".to_string(),
            git_repo_url: "https://github.com/example/minecraft-server.git".to_string(),
            web_port: 8080,
        }
    }
}

impl Config {
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.game_dir)?;
        std::fs::create_dir_all(&self.assets_dir)?;
        std::fs::create_dir_all(&self.versions_dir)?;
        std::fs::create_dir_all(&self.natives_dir)?;
        Ok(())
    }

    pub fn find_java(&self) -> Option<PathBuf> {
        if let Some(ref path) = self.java_path {
            if path.exists() {
                return Some(path.clone());
            }
        }
        
        let candidates = [
            "java",
            "C:\\Program Files\\Java\\*\\bin\\java.exe",
            "C:\\Program Files (x86)\\Java\\*\\bin\\java.exe",
            "%JAVA_HOME%\\bin\\java.exe",
        ];
        
        for candidate in candidates.iter() {
            let path = if candidate.contains('%') {
                std::env::var(candidate.trim_matches('%')).ok().map(|v| PathBuf::from(v).join("bin").join("java.exe"))
            } else if candidate.contains('*') {
                let base = PathBuf::from(candidate.split('*').next().unwrap());
                if base.exists() {
                    std::fs::read_dir(base).ok()?.filter_map(|e| e.ok()).find_map(|e| {
                        let p = e.path().join("bin").join("java.exe");
                        if p.exists() { Some(p) } else { None }
                    })
                } else {
                    None
                }
            } else {
                which::which(candidate).ok()
            };
            
            if let Some(path) = path {
                if path.exists() {
                    return Some(path);
                }
            }
        }
        
        None
    }
}

pub fn load_config() -> Config {
    let config_dir = std::env::current_dir().unwrap().join("data").join("config");
    let config_path = config_dir.join("config.json");
    
    if config_path.exists() {
        match std::fs::read_to_string(&config_path) {
            Ok(content) => serde_json::from_str(&content).unwrap_or_default(),
            Err(_) => Config::default(),
        }
    } else {
        let config = Config::default();
        std::fs::create_dir_all(&config_dir).ok();
        if let Ok(json) = serde_json::to_string_pretty(&config) {
            std::fs::write(config_path, json).ok();
        }
        config
    }
}