use tray_icon::{menu::{Menu, MenuItem, MenuId}, TrayIconBuilder, TrayIconEvent};
use once_cell::sync::OnceCell;
use std::sync::mpsc;
use std::thread;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, PeekMessageW, TranslateMessage,
    MSG, PM_REMOVE,
};

pub enum TrayCommand {
    OpenBrowser,
    Quit,
}

static COMMAND_SENDER: OnceCell<mpsc::Sender<TrayCommand>> = OnceCell::new();

pub fn get_command_receiver() -> mpsc::Receiver<TrayCommand> {
    let (sender, receiver) = mpsc::channel();
    COMMAND_SENDER.set(sender).unwrap();
    receiver
}

fn send_command(command: TrayCommand) {
    if let Some(sender) = COMMAND_SENDER.get() {
        let _ = sender.send(command);
    }
}

fn create_icon() -> tray_icon::Icon {
    let width = 32u32;
    let height = 32u32;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    
    for y in 0..height {
        for x in 0..width {
            let cx = width / 2;
            let cy = height / 2;
            let dx = x as i32 - cx as i32;
            let dy = y as i32 - cy as i32;
            let dist = (dx * dx + dy * dy) as f32;
            let radius = (width / 3) as f32;
            
            if dist <= radius * radius {
                rgba.push(74);
                rgba.push(222);
                rgba.push(128);
                rgba.push(255);
            } else {
                rgba.push(26);
                rgba.push(26);
                rgba.push(46);
                rgba.push(255);
            }
        }
    }
    
    tray_icon::Icon::from_rgba(rgba, width, height).unwrap()
}

pub fn create_tray() {
    thread::spawn(|| {
        let menu = Menu::new();
        
        // 使用 MenuId 创建菜单项
        let open_item = MenuItem::with_id(MenuId::new("open"), "打开", true, None);
        let quit_item = MenuItem::with_id(MenuId::new("quit"), "关闭", true, None);
        
        menu.append(&open_item).unwrap();
        menu.append(&quit_item).unwrap();
        
        let icon = create_icon();
        
        let _tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_tooltip("LCFS Launcher")
            .build()
            .unwrap();
        
        // Win32 消息循环 - 这是 Windows 上托盘图标正常工作的关键
        
        loop {
            unsafe {
                let mut msg: MSG = std::mem::zeroed();
                
                // 使用 PeekMessageW 非阻塞获取消息
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            
            // 处理托盘图标事件（左键点击）
            while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                if let TrayIconEvent::Click { button: tray_icon::MouseButton::Left, .. } = event {
                    send_command(TrayCommand::OpenBrowser);
                }
            }
            
            // 处理菜单事件
            while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                match event.id.0.as_str() {
                    "open" => send_command(TrayCommand::OpenBrowser),
                    "quit" => {
                        send_command(TrayCommand::Quit);
                        return;
                    }
                    _ => {}
                }
            }
            
            // 短暂休眠以避免 CPU 占用过高
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    });
}
