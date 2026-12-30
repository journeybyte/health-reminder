//! 图标生成器：把 `app/assets/brand/icon.svg` 光栅化成各尺寸产物。
//!
//! 用法（在 tools/icon-gen 目录）：`cargo run --release`
//!
//! 产物：
//! - `app/assets/brand/app.ico`        多尺寸（16~256）PNG 压缩条目的 Windows 图标，给 exe 资源用
//! - `app/assets/brand/app.icns`       多尺寸（16~1024）的 macOS 应用图标，打进 .app 的 AppIcon.icns
//! - `app/assets/brand/tray-32.rgba`   32x32 直通（非预乘）RGBA 原始字节，Windows 托盘用
//! - `app/assets/brand/tray-22.rgba`   22x22 直通（非预乘）RGBA 原始字节，macOS 菜单栏用
//! - `app/docs/app-icon.png`           256px 预览图（README / 文档用）

use std::fs;
use std::path::{Path, PathBuf};

/// 需要光栅化的尺寸（px）：16~256 给 .ico，512 / 1024 只给 .icns 用
const ALL_SIZES: [u32; 11] = [16, 20, 24, 32, 40, 48, 64, 128, 256, 512, 1024];
/// .ico 里包含的最大尺寸（ICO 目录的宽高字段只有 1 字节，256 用 0 表示）
const ICO_MAX: u32 = 256;

fn render_pixmap(
    tree: &usvg::Tree,
    base: f32,
    size: u32,
) -> Result<tiny_skia::Pixmap, Box<dyn std::error::Error>> {
    let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("分配 pixmap 失败");
    let scale = size as f32 / base;
    resvg::render(
        tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Ok(pixmap)
}

/// 把 pixmap 反预乘成直通 alpha（tray-icon 的 `from_rgba` 要的是直通 alpha）并写文件。
fn write_tray_rgba(
    out_dir: &Path,
    tree: &usvg::Tree,
    base: f32,
    size: u32,
) -> Result<u64, Box<dyn std::error::Error>> {
    let pixmap = render_pixmap(tree, base, size)?;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for px in pixmap.pixels() {
        let c = px.demultiply();
        rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    let path = out_dir.join(format!("tray-{size}.rgba"));
    fs::write(&path, &rgba)?;
    Ok(rgba.len() as u64)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // tools/icon-gen -> 仓库根 health-reminder/
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("找不到仓库根目录")
        .to_path_buf();

    let svg_path = repo.join("app/assets/brand/icon.svg");
    let svg = fs::read_to_string(&svg_path)?;
    // usvg 会按 svg 的 width/height(1024) 建立坐标系
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())?;
    let tree_size = tree.size();
    let base = tree_size.width().max(tree_size.height());

    let out_dir = repo.join("app/assets/brand");
    let docs_dir = repo.join("app/docs");
    fs::create_dir_all(&out_dir)?;
    fs::create_dir_all(&docs_dir)?;

    // 1) 全尺寸 PNG
    let mut all: Vec<(u32, Vec<u8>)> = Vec::new();
    for size in ALL_SIZES {
        let pixmap = render_pixmap(&tree, base, size)?;
        let png = pixmap.encode_png()?;
        if size == 256 {
            // 文档预览图
            fs::write(docs_dir.join("app-icon.png"), &png)?;
        }
        all.push((size, png));
    }

    // 2) 托盘图标 RGBA：Windows 32px；macOS 菜单栏 22pt
    let tray32 = write_tray_rgba(&out_dir, &tree, base, 32)?;
    let tray22 = write_tray_rgba(&out_dir, &tree, base, 22)?;

    // 3) 组装 .ico：ICONDIR + ICONDIRENTRY* + 每张 PNG 原始字节（Vista+ 支持 PNG 条目）
    let ico_pngs: Vec<&(u32, Vec<u8>)> = all.iter().filter(|(s, _)| *s <= ICO_MAX).collect();
    let mut ico: Vec<u8> = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    ico.extend_from_slice(&(ico_pngs.len() as u16).to_le_bytes());

    // 目录区结束后才是图片数据，偏移量要事先算好
    let mut offset = 6 + 16 * ico_pngs.len() as u32;
    for (size, png) in &ico_pngs {
        // 256 在 ICO 目录里用 0 表示
        let s = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.push(s);
        ico.push(s);
        ico.push(0); // 调色板数
        ico.push(0); // 保留
        ico.extend_from_slice(&1u16.to_le_bytes()); // color planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in &ico_pngs {
        ico.extend_from_slice(png);
    }
    fs::write(out_dir.join("app.ico"), &ico)?;

    // 4) 组装 .icns（macOS 应用图标）：'icns' 魔数 + 总长度 + 若干 (4 字节类型 + 4 字节长度(含 8 字节头) + PNG 数据)
    //    icp4~icp6 = 16/32/64；ic07~ic10 = 128/256/512/1024；ic11~ic14 = @2x 的 32/64/256/512
    let find = |s: u32| -> &[u8] {
        &all.iter()
            .find(|(sz, _)| *sz == s)
            .unwrap_or_else(|| panic!("缺少 {s}px 的 PNG"))
            .1
    };
    let icns_entries: [(&[u8; 4], u32); 11] = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"icp6", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic09", 512),
        (b"ic10", 1024),
        (b"ic11", 32),
        (b"ic12", 64),
        (b"ic13", 256),
        (b"ic14", 512),
    ];
    let mut icns: Vec<u8> = Vec::new();
    icns.extend_from_slice(b"icns");
    icns.extend_from_slice(&0u32.to_be_bytes()); // 总长度先占位，最后回填
    for (tag, size) in icns_entries {
        let png = find(size);
        icns.extend_from_slice(tag);
        icns.extend_from_slice(&((png.len() + 8) as u32).to_be_bytes());
        icns.extend_from_slice(png);
    }
    let icns_total = icns.len() as u32;
    icns[4..8].copy_from_slice(&icns_total.to_be_bytes());
    fs::write(out_dir.join("app.icns"), &icns)?;

    println!(
        "icon-gen done: app.ico ({} sizes, {} bytes), app.icns ({} entries, {} bytes), tray-32.rgba ({} bytes), tray-22.rgba ({} bytes), docs/app-icon.png",
        ico_pngs.len(),
        ico.len(),
        icns_entries.len(),
        icns.len(),
        tray32,
        tray22
    );
    Ok(())
}
