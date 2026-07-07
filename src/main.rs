#![windows_subsystem = "windows"]

use lcfs::config::load_config;
use lcfs::tray::{create_tray, get_command_receiver, TrayCommand};
use lcfs::web::start_server;
use std::process;

#[tokio::main]
async fn main() {
    // 锁定工作目录为 exe 所在目录，确保所有 data/ 文件路径一致
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let _ = std::env::set_current_dir(dir);
        }
    }

    let config = load_config();
    config.ensure_dirs().unwrap();
    
    let web_port = config.web_port;
    let url = format!("http://127.0.0.1:{}", web_port);
    
    println!("LCFS Minecraft Launcher");
    println!("Game directory: {}", config.game_dir.display());
    println!("Starting web server on {}", url);
    
    match open::that(&url) {
        Ok(_) => println!("Opened browser at {}", url),
        Err(e) => println!("Failed to open browser: {}", e),
    }
    
    let command_receiver = get_command_receiver();
    create_tray();
    
    tokio::spawn(async move {
        start_server(config).await;
    });
    
    loop {
        match command_receiver.recv() {
            Ok(TrayCommand::OpenBrowser) => {
                if let Err(e) = open::that(&url) {
                    println!("Failed to open browser: {}", e);
                }
            }
            Ok(TrayCommand::Quit) => {
                println!("Exiting...");
                process::exit(0);
            }
            Err(_) => {
                break;
            }
        }
    }
}