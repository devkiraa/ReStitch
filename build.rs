use image::{ImageFormat, Rgba, RgbaImage};
use std::{
    env,
    io::Cursor,
    path::{Path, PathBuf},
    process::Command,
};

fn icon() -> RgbaImage {
    RgbaImage::from_fn(1024, 1024, |x, y| {
        let (x, y) = (x as i32 / 4, y as i32 / 4);
        let (u, v) = (
            (x - 128).abs().saturating_sub(72).max(0),
            (y - 128).abs().saturating_sub(72).max(0),
        );
        if u * u + v * v > 55 * 55 {
            return Rgba([0; 4]);
        }
        let shade = 70 - (y / 5) as u8;
        let mut color = [shade, shade, shade, 255];
        if (54..202).contains(&x) && (35..221).contains(&y) && x - y < 122 {
            let seam = if x < 113 {
                153 - (x - 54) * 2 / 3
            } else if x < 138 {
                114 + x - 113
            } else {
                139 - (x - 138) * 2 / 3
            };
            if (y - seam).abs() > 6 {
                color = if y < seam {
                    [250, 250, 250, 255]
                } else {
                    [190, 190, 190, 255]
                };
                if x >= 157 && y <= 80 {
                    color = [135, 135, 135, 255]
                }
                if ((76..136).contains(&x) && (69..81).contains(&y))
                    || ((76..178).contains(&x) && (176..188).contains(&y))
                {
                    color = [40, 40, 40, 255]
                }
            }
        }
        Rgba(color)
    })
}
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let base = icon();
    let sizes = [16u32, 24, 32, 48, 64, 128, 256];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut payload = Vec::new();
    for n in sizes {
        let img = image::imageops::resize(&base, n, n, image::imageops::FilterType::Lanczos3);
        let mut png = Cursor::new(Vec::new());
        img.write_to(&mut png, ImageFormat::Png).unwrap();
        let png = png.into_inner();
        if n == 256 {
            std::fs::write(out.join("icon.png"), &png).unwrap()
        }
        ico.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(((6 + 16 * sizes.len() + payload.len()) as u32).to_le_bytes());
        payload.extend(png);
    }
    ico.extend(payload);
    std::fs::write(out.join("app.ico"), ico).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }
    let kits = Path::new(&env::var_os("ProgramFiles(x86)").unwrap_or_default())
        .join("Windows Kits/10/bin");
    let rc = std::fs::read_dir(kits)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("x64/rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into());
    std::fs::write(
        out.join("app.rc"),
        r#"
1 ICON "app.ico"
1 VERSIONINFO
FILEVERSION 1,1,1,0
PRODUCTVERSION 1,1,1,0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "FileDescription", "ReStitch - Paper Reconstruction\0"
   VALUE "FileVersion", "1.1.1\0"
   VALUE "ProductName", "ReStitch\0"
   VALUE "ProductVersion", "1.1.1\0"
   VALUE "OriginalFilename", "ReStitch.exe\0"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
"#,
    )
    .unwrap();
    assert!(
        Command::new(rc)
            .current_dir(&out)
            .args(["/nologo", "/fo", "app.res", "app.rc"])
            .status()
            .unwrap()
            .success()
    );
    println!(
        "cargo:rustc-link-arg-bin=ReStitch={}",
        out.join("app.res").display()
    );
}
