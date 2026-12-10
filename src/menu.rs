use crate::core::{self, ColorEntry, Paths};
use anyhow::{anyhow, Result};
use muda::{IconMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use std::collections::HashMap;
use std::process::Command;
use std::sync::Arc;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::event_loop::EventLoopBuilder;
#[cfg(target_os = "macos")]
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug)]
enum UserEvent {
    Menu(MenuEvent),
}

struct AppState {
    palette: Vec<ColorEntry>,
    current: Option<usize>,
    running: bool,
}

impl AppState {
    fn refresh(&mut self, paths: &Paths) {
        self.palette = core::load_palette(paths).unwrap_or_default();
        self.current = core::current_index(paths);
        self.running = core::rotation_running();
    }
}

fn load_icons(paths: &Paths, palette: &[ColorEntry], appearance: &str) -> HashMap<String, muda::Icon> {
    let mut icons = HashMap::new();
    for entry in palette {
        let path = paths
            .preview_dir
            .join(format!("{}.{}.png", entry.slug, appearance));
        if let Ok(image) = image::open(&path) {
            let rgba = image.to_rgba8();
            let (width, height) = rgba.dimensions();
            if let Ok(icon) = muda::Icon::from_rgba(rgba.into_raw(), width, height) {
                icons.insert(format!("{}.{}", entry.slug, appearance), icon);
            }
        }
    }
    icons
}

#[cfg(target_os = "macos")]
fn attributed_title(
    preview_path: &std::path::Path,
    hex: &str,
    text: &str,
) -> Option<objc2::rc::Retained<objc2_foundation::NSAttributedString>> {
    use objc2::AllocAnyThread;
    use objc2_app_kit::{
        NSAttributedStringAttachmentConveniences, NSColor, NSForegroundColorAttributeName, NSImage,
        NSTextAttachment,
    };
    use objc2_foundation::{NSAttributedString, NSMutableAttributedString, NSRange, NSString, NSSize};

    let attributed = NSMutableAttributedString::new();
    let path = NSString::from_str(&preview_path.to_string_lossy());
    if let Some(image) = NSImage::initWithContentsOfFile(NSImage::alloc(), &path) {
        image.setSize(NSSize::new(18.0, 18.0));
        let attachment = NSTextAttachment::new();
        attachment.setImage(Some(&image));
        attributed.appendAttributedString(
            &NSAttributedString::attributedStringWithAttachment(&attachment),
        );
        attributed.appendAttributedString(&NSAttributedString::from_nsstring(&NSString::from_str(
            "  ",
        )));
    } else {
        let square = NSMutableAttributedString::from_nsstring(&NSString::from_str("■  "));
        let value = hex.trim_start_matches('#');
        let parse = |start: usize| {
            u8::from_str_radix(&value[start..start + 2], 16).unwrap_or(0) as f64 / 255.0
        };
        let color =
            NSColor::colorWithSRGBRed_green_blue_alpha(parse(0), parse(2), parse(4), 1.0);
        unsafe {
            square.addAttribute_value_range(
                NSForegroundColorAttributeName,
                &color,
                NSRange::new(0, 1),
            );
        }
        attributed.appendAttributedString(&square);
    }
    attributed.appendAttributedString(&NSAttributedString::from_nsstring(&NSString::from_str(text)));
    Some(attributed.into_super())
}

fn build_menu(
    state: &AppState,
    icons: &HashMap<String, muda::Icon>,
    appearance: &str,
    paths: &Paths,
) -> Result<Menu> {
    let menu = Menu::new();
    let header = MenuItem::new("光标颜色", false, None);
    menu.append(&header)?;

    let current_text = if let Some(index) = state.current {
        if let Some(entry) = state.palette.get(index) {
            format!("当前：{}  {}", entry.name, entry.hex)
        } else {
            "当前：未知".to_string()
        }
    } else {
        "当前：系统默认 / 其他主题".to_string()
    };
    let current_item = MenuItem::new(current_text, false, None);
    menu.append(&current_item)?;
    menu.append(&PredefinedMenuItem::separator())?;

    if state.palette.is_empty() {
        let error = MenuItem::new("palette.json 读取失败", false, None);
        menu.append(&error)?;
    } else {
        for (index, entry) in state.palette.iter().enumerate() {
            let check = if state.current == Some(index) { "✓ " } else { "" };
            let title = format!("{}{}   {}", check, entry.name, entry.hex);
            let icon = icons.get(&format!("{}.{}", entry.slug, appearance)).cloned();
            let preview_path = paths
                .preview_dir
                .join(format!("{}.{}.png", entry.slug, appearance));
            let item = IconMenuItem::with_id(format!("color:{index}"), title.clone(), true, None, None);
            menu.append(&item)?;
            #[cfg(target_os = "macos")]
            if let Some(attributed) = attributed_title(&preview_path, &entry.hex, &title) {
                item.set_attributed_title(Some(&attributed));
            }
            if let Some(icon) = icon {
                item.set_icon(Some(icon));
            }
        }
    }

    menu.append(&PredefinedMenuItem::separator())?;
    let rotation_title = if state.running {
        "自动轮换：运行中（点击暂停）"
    } else {
        "自动轮换：已停止（点击开启）"
    };
    let rotation = MenuItem::with_id("toggle-rotation", rotation_title, true, None);
    menu.append(&rotation)?;
    let next = MenuItem::with_id("next-color", "立即随机切换", true, None);
    menu.append(&next)?;
    menu.append(&PredefinedMenuItem::separator())?;
    let white = MenuItem::with_id("white", "恢复白色（停止轮换）", true, None);
    menu.append(&white)?;
    let preview = MenuItem::with_id(
        "preview",
        format!("打开 {} 色预览", state.palette.len()),
        true,
        None,
    );
    menu.append(&preview)?;

    menu.append(&PredefinedMenuItem::separator())?;
    let quit = MenuItem::with_id("quit", "退出菜单栏 App", true, None);
    menu.append(&quit)?;

    Ok(menu)
}

fn handle_event(
    id: &str,
    paths: &Paths,
    state: &mut AppState,
    tray: &TrayIcon,
    icons: &HashMap<String, muda::Icon>,
    appearance: &str,
) -> Result<()> {
    match id {
        "toggle-rotation" => {
            if state.running {
                core::rotate_stop(paths)?;
            } else {
                core::rotate_start(paths)?;
            }
        }
        "next-color" => {
            core::rotate_next(paths)?;
        }
        "white" => {
            let _ = core::rotate_stop(paths);
            core::apply_cape(&paths.light_cape())?;
        }
        "preview" => {
            let _ = Command::new("/usr/bin/open")
                .arg(
                    paths
                        .preview_dir
                        .join(format!("cursor-palette-{}.png", state.palette.len())),
                )
                .spawn();
        }
        "quit" => std::process::exit(0),
        other if other.starts_with("color:") => {
            let index: usize = other["color:".len()..]
                .parse()
                .map_err(|_| anyhow!("无效颜色索引: {other}"))?;
            core::apply_index(paths, index)?;
        }
        _ => {}
    }

    state.refresh(paths);
    let new_menu = build_menu(state, icons, appearance, paths)?;
    tray.set_menu(Some(Box::new(new_menu)));
    Ok(())
}

#[cfg(target_os = "macos")]
fn native_palette_icon() -> Result<Icon> {
    use objc2_app_kit::{NSFontWeightSemibold, NSImage, NSImageSymbolConfiguration};
    use objc2_foundation::NSString;
    use std::ptr::NonNull;

    let symbol_name = NSString::from_str("paintpalette.fill");
    let description = NSString::from_str("选择光标颜色");
    let ns_image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
        &symbol_name,
        Some(&description),
    )
    .ok_or_else(|| anyhow!("找不到 SF Symbol: paintpalette.fill"))?;
    let configuration = unsafe {
        NSImageSymbolConfiguration::configurationWithPointSize_weight(42.0, NSFontWeightSemibold)
    };
    let ns_image = ns_image
        .imageWithSymbolConfiguration(&configuration)
        .ok_or_else(|| anyhow!("SF Symbol 配置失败"))?;
    let tiff = ns_image
        .TIFFRepresentation()
        .ok_or_else(|| anyhow!("SF Symbol 无法生成 TIFF"))?;
    let length = tiff.length();
    let mut bytes = vec![0u8; length];
    unsafe {
        tiff.getBytes_length(
            NonNull::new_unchecked(bytes.as_mut_ptr().cast()),
            length,
        );
    }
    let rgba = image::load_from_memory(&bytes)
        .map_err(|error| anyhow!("解析 SF Symbol 图标失败: {error}"))?
        .to_rgba8();
    let rgba = image::imageops::resize(&rgba, 36, 36, image::imageops::FilterType::Lanczos3);
    let (width, height) = rgba.dimensions();
    Icon::from_rgba_with_scale(rgba.into_raw(), width, height, 2.0)
        .map_err(|error| anyhow!("生成菜单栏原生图标失败: {error}"))
}

fn make_tray_icon() -> Result<Icon> {
    #[cfg(target_os = "macos")]
    {
        if let Ok(icon) = native_palette_icon() {
            return Ok(icon);
        }
    }
    make_color_wheel_icon()
}

fn make_color_wheel_icon() -> Result<Icon> {
    let scale = 4u32;
    let size = 22u32 * scale;
    let center = (size as f32 - 1.0) / 2.0;
    let colors = [
        [255, 107, 107, 255],
        [255, 169, 77, 255],
        [255, 224, 102, 255],
        [105, 219, 124, 255],
        [77, 171, 247, 255],
        [177, 151, 252, 255],
    ];
    let mut image = image::RgbaImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            let dx = (x as f32 + 0.5 - center) / scale as f32;
            let dy = (y as f32 + 0.5 - center) / scale as f32;
            let distance = (dx * dx + dy * dy).sqrt();
            if distance > 10.0 || distance < 3.2 {
                continue;
            }
            if distance > 9.2 {
                image.put_pixel(x, y, image::Rgba([46, 46, 52, 255]));
                continue;
            }
            let angle = dy.atan2(dx);
            let sector = (((angle + std::f32::consts::PI) / (2.0 * std::f32::consts::PI)) * 6.0)
                as usize
                % 6;
            image.put_pixel(x, y, image::Rgba(colors[sector]));
        }
    }
    let resized = image::imageops::resize(&image, 36, 36, image::imageops::FilterType::Lanczos3);
    Icon::from_rgba_with_scale(resized.into_raw(), 36, 36, 2.0)
        .map_err(|error| anyhow!("生成菜单栏图标失败: {error}"))
}

pub fn run(paths: Paths) -> Result<()> {
    let mut state = AppState {
        palette: Vec::new(),
        current: None,
        running: false,
    };
    state.refresh(&paths);
    let appearance = core::appearance();
    let icons = load_icons(&paths, &state.palette, &appearance);

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        let mut event_loop = event_loop;
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
        return run_loop(event_loop, paths, state, icons, appearance);
    }
    #[cfg(not(target_os = "macos"))]
    {
        anyhow::bail!("菜单栏 App 仅支持 macOS")
    }
}

#[cfg(target_os = "macos")]
fn run_loop(
    event_loop: EventLoop<UserEvent>,
    paths: Paths,
    mut state: AppState,
    icons: HashMap<String, muda::Icon>,
    appearance: String,
) -> Result<()> {
    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(UserEvent::Menu(event));
    })));

    let menu = build_menu(&state, &icons, &appearance, &paths)?;
    let tray = TrayIconBuilder::new()
        .with_tooltip("光标颜色")
        .with_autosave_name("CursorPalette")
        .with_menu(Box::new(menu))
        .with_icon_templated(make_tray_icon()?)
        .build()
        .map_err(|error| anyhow!("创建菜单栏图标失败: {error}"))?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::UserEvent(UserEvent::Menu(event)) => {
                let id = event.id().0.clone();
                if let Err(error) =
                    handle_event(&id, &paths, &mut state, &tray, &icons, &appearance)
                {
                    eprintln!("w11cursor menu: {error:#}");
                }
            }
            _ => {}
        }
    });
}
