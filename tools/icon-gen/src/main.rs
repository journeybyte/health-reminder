//! 图标生成器：把 `app/assets/brand/icon.svg` 光栅化成各尺寸产物。
//!
//! 用法（在 tools/icon-gen 目录）：`cargo run --release`
//!
//! 产物：
//! - `app/assets/brand/app.ico`        多尺寸（16~256）PNG 压缩条目的 Windows 图标，给 exe 资源用
//! - `app/assets/brand/tray-32.rgba`   32x32 直通（非预乘）RGBA 原始字节，运行时给 tray-icon 用
//! - `app/docs/app-icon.png`           256px 预览图（README / 文档用）

use std::fs;
use std::path::PathBuf;

/// 需要生成的尺寸（px）
const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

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

    let mut pngs: Vec<(u32, Vec<u8>)> = Vec::new();
    for size in SIZES {
        let mut pixmap = tiny_skia::Pixmap::new(size, size).expect("分配 pixmap 失败");
        let scale = size as f32 / base;
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale, scale),
            &mut pixmap.as_mut(),
        );
        let png = pixmap.encode_png()?;

        if size == 256 {
            // 文档预览图
            fs::write(docs_dir.join("app-icon.png"), &png)?;
        }
        if size == 32 {
            // tray-icon 的 from_rgba 要的是直通 alpha（非预乘）；tiny-skia 内部是预乘，这里反预乘后写出
            let mut rgba = Vec::with_capacity((size * size * 4) as usize);
            for px in pixmap.pixels() {
                let c = px.demultiply();
                rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
            }
            fs::write(out_dir.join("tray-32.rgba"), &rgba)?;
        }
        pngs.push((size, png));
    }

    // 组装 .ico：ICONDIR + ICONDIRENTRY* + 每张 PNG 原始字节（Vista+ 支持 PNG 条目）
    let mut ico: Vec<u8> = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes()); // reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // type = icon
    ico.extend_from_slice(&(pngs.len() as u16).to_le_bytes());

    // 目录区结束后才是图片数据，偏移量要事先算好
    let mut offset = 6 + 16 * pngs.len() as u32;
    for (size, png) in &pngs {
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
    for (_, png) in &pngs {
        ico.extend_from_slice(png);
    }
    fs::write(out_dir.join("app.ico"), &ico)?;

    println!(
        "icon-gen done: app.ico ({} sizes, {} bytes), tray-32.rgba ({} bytes), docs/app-icon.png",
        pngs.len(),
        ico.len(),
        fs::metadata(out_dir.join("tray-32.rgba"))?.len()
    );
    Ok(())
}
