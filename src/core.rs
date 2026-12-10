use anyhow::{anyhow, bail, Context, Result};
use chrono::Local;
use image::imageops::FilterType;
use image::RgbaImage;
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const MOUSECLOAK: &str = "/Applications/Mousecape.app/Contents/MacOS/mousecloak";

#[derive(Debug, Clone, Deserialize)]
pub struct ColorEntry {
    pub name: String,
    pub slug: String,
    pub hex: String,
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub base: PathBuf,
    pub rotate_dir: PathBuf,
    pub preview_dir: PathBuf,
    pub palette: PathBuf,
    pub state: PathBuf,
    pub rotate_log: PathBuf,
    pub rotate_plist: PathBuf,
}

impl Paths {
    pub fn new() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let base = home.join("Library/Application Support/Mousecape");
        Self {
            rotate_dir: base.join("capes/rotate"),
            preview_dir: base.join("cursor-previews"),
            palette: base.join("palette.json"),
            state: base.join("rotate-state"),
            rotate_log: home.join("Library/Logs/w11cursor-rotate.log"),
            rotate_plist: home.join("Library/LaunchAgents/local.w11cursor.rotate.plist"),
            base,
        }
    }

    pub fn light_cape(&self) -> PathBuf {
        self.base.join("capes/local.w11concept.light.cape")
    }
    pub fn dark_cape(&self) -> PathBuf {
        self.base.join("capes/local.w11concept.dark.cape")
    }
    pub fn pink_cape(&self) -> PathBuf {
        self.base.join("capes/local.w11concept.pink.cape")
    }
    pub fn pink_dark_cape(&self) -> PathBuf {
        self.base.join("capes/local.w11concept.pink-dark.cape")
    }
    pub fn rotate_cape(&self, slug: &str, appearance: &str) -> PathBuf {
        self.rotate_dir.join(format!("{slug}.{appearance}.cape"))
    }
}

pub fn load_palette(paths: &Paths) -> Result<Vec<ColorEntry>> {
    let file = fs::File::open(&paths.palette)
        .with_context(|| format!("打开调色板失败: {}", paths.palette.display()))?;
    let entries: Vec<ColorEntry> = serde_json::from_reader(file).context("解析 palette.json 失败")?;
    Ok(entries)
}

pub fn appearance() -> String {
    // The light capes are the ones that keep the black outline the user wants.
    // Do not follow macOS appearance here: the dark capes are outline-less.
    "light".to_string()
}

pub fn apply_cape(path: &Path) -> Result<()> {
    if !path.exists() {
        bail!("找不到 cape: {}", path.display());
    }
    let output = Command::new(MOUSECLOAK)
        .arg("--apply")
        .arg(path)
        .output()
        .with_context(|| format!("启动 mousecloak 失败: {}", MOUSECLOAK))?;
    if !output.status.success() {
        bail!(
            "mousecloak 应用失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    println!("{}", String::from_utf8_lossy(&output.stdout).trim());
    force_cursor_refresh();
    // Menu tracking can swallow the synthetic event; retry right after the menu closes.
    let _ = std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(80));
        force_cursor_refresh();
        std::thread::sleep(std::time::Duration::from_millis(120));
        force_cursor_refresh();
    });
    Ok(())
}

#[cfg(target_os = "macos")]
mod cgs_private {
    use std::ffi::c_void;
    use std::os::raw::{c_char, c_int};

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGPoint {
        pub x: f64,
        pub y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGSize {
        pub width: f64,
        pub height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct CGRect {
        pub origin: CGPoint,
        pub size: CGSize,
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        pub fn CGSMainConnectionID() -> c_int;
        pub fn CGSGetGlobalCursorDataSize(cid: c_int, out_size: *mut c_int) -> c_int;
        pub fn CGSGetGlobalCursorData(
            cid: c_int,
            data: *mut c_void,
            out_data_size: *mut c_int,
            out_row_bytes: *mut c_int,
            out_rect: *mut CGRect,
            out_hot_spot: *mut CGPoint,
            out_depth: *mut c_int,
            out_components: *mut c_int,
            out_bits_per_component: *mut c_int,
        ) -> c_int;
        pub fn CGSCreateRegisteredCursorImage(
            cid: c_int,
            cursor_name: *const c_char,
            out_hot_spot: *mut CGPoint,
        ) -> *mut c_void;
        pub fn CGImageGetWidth(image: *mut c_void) -> usize;
        pub fn CGImageGetHeight(image: *mut c_void) -> usize;
        pub fn CGImageGetBytesPerRow(image: *mut c_void) -> usize;
        pub fn CGImageGetDataProvider(image: *mut c_void) -> *mut c_void;
        pub fn CGDataProviderCopyData(provider: *mut c_void) -> *mut c_void;
        pub fn CFDataGetBytePtr(data: *mut c_void) -> *const u8;
        pub fn CFDataGetLength(data: *mut c_void) -> isize;
        pub fn CGImageRelease(image: *mut c_void);
        pub fn CGSSetConnectionProperty(
            cid: c_int,
            target_cid: c_int,
            key: *mut c_void,
            value: *mut c_void,
        ) -> c_int;
        pub fn CGSSetRegisteredCursor(
            cid: c_int,
            cursor_name: *const c_char,
            seed: *mut c_int,
        ) -> c_int;
        pub fn CGSRevealCursor(cid: c_int) -> c_int;
        pub fn CFStringCreateWithCString(
            alloc: *mut c_void,
            c_str: *const c_char,
            encoding: u32,
        ) -> *mut c_void;
        pub fn CFRelease(value: *mut c_void);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        pub static kCFBooleanTrue: *mut c_void;
    }
}

#[cfg(target_os = "macos")]
fn cursor_alpha_hash(bytes: &[u8], width: usize, height: usize, row_bytes: usize) -> u64 {
    let mut hash = 1469598103934665603u64;
    for y in 0..height {
        for x in 0..width {
            let index = y * row_bytes + x * 4 + 3;
            if index < bytes.len() {
                hash ^= bytes[index] as u64;
                hash = hash.wrapping_mul(1099511628211);
            }
        }
    }
    hash
}

#[cfg(target_os = "macos")]
fn registered_cursor_alpha_hash(cid: i32, name: &str) -> Option<u64> {
    use std::ffi::CString;

    let name = CString::new(name).ok()?;
    unsafe {
        let mut hot_spot = cgs_private::CGPoint::default();
        let image = cgs_private::CGSCreateRegisteredCursorImage(
            cid,
            name.as_ptr(),
            &mut hot_spot,
        );
        if image.is_null() {
            return None;
        }
        let width = cgs_private::CGImageGetWidth(image);
        let height = cgs_private::CGImageGetHeight(image);
        let row_bytes = cgs_private::CGImageGetBytesPerRow(image);
        let provider = cgs_private::CGImageGetDataProvider(image);
        if provider.is_null() || width == 0 || height == 0 {
            cgs_private::CGImageRelease(image);
            return None;
        }
        let data = cgs_private::CGDataProviderCopyData(provider);
        if data.is_null() {
            cgs_private::CGImageRelease(image);
            return None;
        }
        let length = cgs_private::CFDataGetLength(data);
        let ptr = cgs_private::CFDataGetBytePtr(data);
        let hash = if length > 0 && !ptr.is_null() {
            let bytes = std::slice::from_raw_parts(ptr, length as usize);
            Some(cursor_alpha_hash(bytes, width, height, row_bytes))
        } else {
            None
        };
        cgs_private::CFRelease(data);
        cgs_private::CGImageRelease(image);
        hash
    }
}

#[cfg(target_os = "macos")]
fn force_cursor_refresh() {
    use std::ffi::CString;
    use std::os::raw::c_int;
    use std::sync::Mutex;

    static REFRESH_LOCK: Mutex<()> = Mutex::new(());
    let _guard = REFRESH_LOCK.lock().ok();

    // Cursor names, in priority order. ArrowS and IBeamS are the names macOS
    // 26/27 actually draws; Alias and cursor.13 share the pointing-hand shape.
    const NAMES: &[&str] = &[
        "com.apple.coregraphics.ArrowS",
        "com.apple.coregraphics.IBeamS",
        "com.apple.coregraphics.Alias",
        "com.apple.cursor.13",
        "com.apple.coregraphics.Arrow",
        "com.apple.coregraphics.IBeam",
        "com.apple.coregraphics.ArrowCtx",
        "com.apple.coregraphics.Copy",
        "com.apple.coregraphics.Move",
        "com.apple.coregraphics.Wait",
        "com.apple.coregraphics.Empty",
        "com.apple.cursor.3",
        "com.apple.cursor.4",
        "com.apple.cursor.7",
        "com.apple.cursor.8",
        "com.apple.cursor.17",
        "com.apple.cursor.18",
        "com.apple.cursor.19",
        "com.apple.cursor.20",
        "com.apple.cursor.21",
        "com.apple.cursor.22",
        "com.apple.cursor.23",
        "com.apple.cursor.25",
        "com.apple.cursor.26",
        "com.apple.cursor.27",
        "com.apple.cursor.28",
        "com.apple.cursor.29",
        "com.apple.cursor.30",
        "com.apple.cursor.31",
        "com.apple.cursor.32",
        "com.apple.cursor.33",
        "com.apple.cursor.34",
        "com.apple.cursor.35",
        "com.apple.cursor.36",
        "com.apple.cursor.37",
        "com.apple.cursor.38",
        "com.apple.cursor.39",
        "com.apple.cursor.40",
    ];

    unsafe {
        let cid = cgs_private::CGSMainConnectionID();
        if cid <= 0 {
            return;
        }

        // Background/accessory apps are otherwise silently ignored by
        // CGSSetRegisteredCursor, even though it returns kCGErrorSuccess.
        let key = cgs_private::CFStringCreateWithCString(
            std::ptr::null_mut(),
            b"SetsCursorInBackground\0".as_ptr().cast(),
            0x0800_0100,
        );
        if key.is_null() {
            return;
        }
        let _ = cgs_private::CGSSetConnectionProperty(
            cid,
            cid,
            key,
            cgs_private::kCFBooleanTrue,
        );
        cgs_private::CFRelease(key);

        let mut size: c_int = 0;
        if cgs_private::CGSGetGlobalCursorDataSize(cid, &mut size) != 0 || size <= 0 {
            return;
        }
        let mut buffer = vec![0u8; size as usize];
        let mut data_size: c_int = size;
        let mut row_bytes: c_int = 0;
        let mut rect = cgs_private::CGRect::default();
        let mut hot_spot = cgs_private::CGPoint::default();
        let mut depth: c_int = 0;
        let mut components: c_int = 0;
        let mut bits_per_component: c_int = 0;
        if cgs_private::CGSGetGlobalCursorData(
            cid,
            buffer.as_mut_ptr().cast(),
            &mut data_size,
            &mut row_bytes,
            &mut rect,
            &mut hot_spot,
            &mut depth,
            &mut components,
            &mut bits_per_component,
        ) != 0
            || row_bytes <= 0
        {
            return;
        }

        let width = rect.size.width as usize;
        let height = rect.size.height as usize;
        let current_alpha = cursor_alpha_hash(&buffer, width, height, row_bytes as usize);

        // Find the registered cursor whose alpha mask is the one currently on
        // screen. This preserves the exact shape (arrow, I-beam, hand, resize,
        // crosshair, ...) while asking WindowServer for the newly applied cape.
        let mut matched: Option<&str> = None;
        for name in NAMES {
            if let Some(hash) = registered_cursor_alpha_hash(cid, name) {
                if hash == current_alpha {
                    matched = Some(name);
                    break;
                }
            }
        }

        let Some(name) = matched else {
            return;
        };
        let Ok(name) = CString::new(name) else {
            return;
        };
        let mut seed = 0;
        let _ = cgs_private::CGSSetRegisteredCursor(cid, name.as_ptr(), &mut seed);
        let _ = cgs_private::CGSRevealCursor(cid);
    }
}

#[cfg(not(target_os = "macos"))]
fn force_cursor_refresh() {}

pub fn reset_cursor() -> Result<()> {
    let output = Command::new(MOUSECLOAK)
        .arg("--reset")
        .output()
        .context("启动 mousecloak 失败")?;
    if !output.status.success() {
        bail!(
            "恢复系统光标失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    println!("已还原为系统原版光标");
    Ok(())
}

pub fn current_cape() -> String {
    let output = Command::new("/usr/bin/defaults")
        .args([
            "-currentHost",
            "read",
            "com.alexzielenski.Mousecape",
            "MCAppliedCursor",
        ])
        .output();
    if let Ok(output) = output {
        if output.status.success() {
            return String::from_utf8_lossy(&output.stdout).trim().to_string();
        }
    }
    String::new()
}

pub fn current_index(paths: &Paths) -> Option<usize> {
    let cape = current_cape();
    if cape == "local.w11concept.pink" {
        return Some(0);
    }
    let rest = cape.strip_prefix("local.w11cursor.rotate.")?;
    let slug = rest.split('.').next()?;
    let palette = load_palette(paths).ok()?;
    palette.iter().position(|entry| entry.slug == slug)
}

pub fn read_state(paths: &Paths) -> i64 {
    fs::read_to_string(&paths.state)
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(-1)
}

pub fn write_state(paths: &Paths, index: usize) -> Result<()> {
    fs::write(&paths.state, index.to_string()).context("写入 rotate-state 失败")
}

pub fn append_rotate_log(paths: &Paths, text: &str) -> Result<()> {
    let line = format!("{} {}\n", Local::now().format("%Y-%m-%d %H:%M:%S"), text);
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&paths.rotate_log)
        .with_context(|| format!("打开日志失败: {}", paths.rotate_log.display()))?;
    file.write_all(line.as_bytes()).context("写入日志失败")
}

pub fn apply_index(paths: &Paths, index: usize) -> Result<usize> {
    let palette = load_palette(paths)?;
    let entry = palette
        .get(index)
        .ok_or_else(|| anyhow!("颜色索引超出范围: {index}"))?;
    let appearance = appearance();
    let cape = paths.rotate_cape(&entry.slug, &appearance);
    apply_cape(&cape)?;
    write_state(paths, index)?;
    append_rotate_log(
        paths,
        &format!("goto {} ({}) {}", entry.name, entry.hex, appearance),
    )?;
    Ok(index)
}

pub fn apply_named(paths: &Paths, color: &str) -> Result<()> {
    match color {
        "white" | "light" => apply_cape(&paths.light_cape()),
        "dark" => apply_cape(&paths.dark_cape()),
        "pink" => apply_cape(&paths.pink_cape()),
        "pink-dark" => apply_cape(&paths.pink_dark_cape()),
        "off" | "reset" => reset_cursor(),
        other => {
            let palette = load_palette(paths)?;
            let index = palette
                .iter()
                .position(|entry| entry.slug == other || entry.name == other)
                .ok_or_else(|| anyhow!("未知颜色: {other}"))?;
            apply_index(paths, index)?;
            Ok(())
        }
    }
}

pub fn rotation_running() -> bool {
    let output = Command::new("launchctl").arg("list").output();
    if let Ok(output) = output {
        return String::from_utf8_lossy(&output.stdout).contains("local.w11cursor.rotate");
    }
    false
}

pub fn rotate_next(paths: &Paths) -> Result<usize> {
    let palette = load_palette(paths)?;
    if palette.is_empty() {
        bail!("调色板为空");
    }
    let last = read_state(paths);
    let next = ((last + 1).rem_euclid(palette.len() as i64)) as usize;
    apply_index(paths, next)
}

pub fn rotate_resume(paths: &Paths) -> Result<usize> {
    let palette = load_palette(paths)?;
    if palette.is_empty() {
        bail!("调色板为空");
    }
    let last = read_state(paths);
    let index = if last < 0 { 0 } else { (last as usize) % palette.len() };
    apply_index(paths, index)
}

pub fn rotate_start(paths: &Paths) -> Result<()> {
    let _ = Command::new("launchctl")
        .args(["unload", &paths.rotate_plist.to_string_lossy()])
        .output();
    let output = Command::new("launchctl")
        .args(["load", "-w", &paths.rotate_plist.to_string_lossy()])
        .output()
        .context("启动轮换服务失败")?;
    if !output.status.success() {
        bail!(
            "启动轮换服务失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    rotate_next(paths)?;
    println!("已开启自动轮换：每 3600 秒换一次（可用 w11cursor rotate stop 停止）");
    Ok(())
}

pub fn rotate_stop(paths: &Paths) -> Result<()> {
    let _ = Command::new("launchctl")
        .args(["unload", &paths.rotate_plist.to_string_lossy()])
        .output();
    println!("已停止自动轮换，当前颜色保持不变");
    Ok(())
}

fn plist_integer(path: &Path, key: &str) -> Option<i64> {
    let value = plist::Value::from_file(path).ok()?;
    let dict = value.as_dictionary()?;
    dict.get(key)?.as_signed_integer()
}

pub fn rotate_status(paths: &Paths) -> Result<()> {
    let palette = load_palette(paths)?;
    let last = read_state(paths);
    let running = if rotation_running() { "运行中" } else { "未运行" };
    let interval = plist_integer(&paths.rotate_plist, "StartInterval").unwrap_or(3600);
    println!("自动轮换: {running}");
    println!("间隔: {interval} 秒");
    if last >= 0 && !palette.is_empty() {
        let entry = &palette[(last as usize) % palette.len()];
        println!("上次: {} ({})", entry.name, entry.hex);
    } else {
        println!("上次: 尚未轮换");
    }
    if !palette.is_empty() {
        let next = ((last + 1).rem_euclid(palette.len() as i64)) as usize;
        let entry = &palette[next];
        println!("下一色: {} ({})", entry.name, entry.hex);
    }
    let current = current_cape();
    println!("当前生效: {}", if current.is_empty() { "系统原版" } else { &current });
    Ok(())
}

pub fn rotate_interval(paths: &Paths, seconds: i64) -> Result<()> {
    let mut value = plist::Value::from_file(&paths.rotate_plist)
        .with_context(|| format!("读取失败: {}", paths.rotate_plist.display()))?;
    let dict = value
        .as_dictionary_mut()
        .ok_or_else(|| anyhow!("rotate plist 格式不正确"))?;
    dict.insert(
        "StartInterval".to_string(),
        plist::Value::Integer(seconds.into()),
    );
    value.to_file_xml(&paths.rotate_plist)?;
    if rotation_running() {
        let _ = Command::new("launchctl")
            .args(["unload", &paths.rotate_plist.to_string_lossy()])
            .output();
        let _ = Command::new("launchctl")
            .args(["load", "-w", &paths.rotate_plist.to_string_lossy()])
            .output();
    }
    println!("轮换间隔已改为: {seconds} 秒");
    Ok(())
}

fn arrow_png(path: &Path) -> Result<Vec<u8>> {
    let value = plist::Value::from_file(path)
        .with_context(|| format!("读取 cape 失败: {}", path.display()))?;
    let dict = value
        .as_dictionary()
        .ok_or_else(|| anyhow!("cape 不是字典"))?;
    let cursors = dict
        .get("Cursors")
        .and_then(|value| value.as_dictionary())
        .ok_or_else(|| anyhow!("cape 缺少 Cursors"))?;
    let arrow = cursors
        .get("com.apple.coregraphics.Arrow")
        .and_then(|value| value.as_dictionary())
        .ok_or_else(|| anyhow!("cape 缺少 Arrow 光标"))?;
    let reps = arrow
        .get("Representations")
        .and_then(|value| value.as_array())
        .ok_or_else(|| anyhow!("cape 缺少 Representations"))?;
    let data = reps
        .get(1)
        .or_else(|| reps.get(0))
        .and_then(|value| value.as_data())
        .ok_or_else(|| anyhow!("Arrow 没有 PNG 数据"))?;
    Ok(data.to_vec())
}

pub fn generate_previews(paths: &Paths) -> Result<usize> {
    let palette = load_palette(paths)?;
    fs::create_dir_all(&paths.preview_dir)?;
    let mut count = 0;
    for entry in &palette {
        for theme in ["light", "dark"] {
            let cape = paths.rotate_cape(&entry.slug, theme);
            let png = arrow_png(&cape)?;
            let source = image::load_from_memory(&png)
                .with_context(|| format!("解码 Arrow PNG 失败: {}", cape.display()))?
                .to_rgba8();
            let (width, height) = source.dimensions();
            let mut min_x = width;
            let mut min_y = height;
            let mut max_x = 0;
            let mut max_y = 0;
            for (x, y, pixel) in source.enumerate_pixels() {
                if pixel[3] > 0 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x + 1);
                    max_y = max_y.max(y + 1);
                }
            }
            let cropped = if min_x < max_x && min_y < max_y {
                image::imageops::crop_imm(&source, min_x, min_y, max_x - min_x, max_y - min_y)
                    .to_image()
            } else {
                source
            };
            let resized = image::imageops::resize(&cropped, 36, 36, FilterType::Lanczos3);
            let mut canvas = RgbaImage::new(40, 40);
            let x = ((40 - resized.width()) / 2) as i64;
            let y = ((40 - resized.height()) / 2) as i64;
            image::imageops::overlay(&mut canvas, &resized, x, y);
            canvas.save(paths.preview_dir.join(format!("{}.{}.png", entry.slug, theme)))?;
            count += 1;
        }
    }
    println!("generated {count} cursor previews in {}", paths.preview_dir.display());
    Ok(count)
}
