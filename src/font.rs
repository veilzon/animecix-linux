//! Gömülü Sora yazı tipi: arayüz için fontconfig kaydı + mpv OSD/altyazı.

use std::ffi::{c_char, c_void, CString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub const FONT_STYLE: &str = "Sora SemiBold";
const FONT_FILE: &str = "Sora[wght].ttf";
const FONT_BYTES: &[u8] = include_bytes!("../assets/fonts/Sora[wght].ttf");

pub fn fonts_dir() -> PathBuf {
    std::env::temp_dir().join("animecix-fonts")
}

/// Fontu bir kez yazar, dizini döner. Başarısızlıkta None
/// (mpv sistem varsayılanıyla açılır, çökme yok).
pub fn ensure_fonts() -> Option<PathBuf> {
    let dir = fonts_dir();
    let target = dir.join(FONT_FILE);
    if !target.exists() {
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&target, FONT_BYTES).ok()?;
    }
    Some(dir)
}

/// Gömülü Sora'yı fontconfig'e yalnızca bu süreç için ekler.
/// GTK/Pango başlamadan önce çağrılır; sistem fontu kurulmaz.
pub fn register_ui_font() -> bool {
    let Some(dir) = ensure_fonts() else {
        return false;
    };
    register_font_file(&dir.join(FONT_FILE))
}

fn register_font_file(path: &Path) -> bool {
    let Ok(cpath) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    unsafe {
        let Ok(lib) = libloading::Library::new("libfontconfig.so.1") else {
            return false;
        };
        let Ok(get_current) =
            lib.get::<unsafe extern "C" fn() -> *mut c_void>(b"FcConfigGetCurrent\0")
        else {
            return false;
        };
        let Ok(add_file) = lib.get::<unsafe extern "C" fn(*mut c_void, *const c_char) -> i32>(
            b"FcConfigAppFontAddFile\0",
        ) else {
            return false;
        };
        let cfg = get_current();
        if cfg.is_null() {
            return false;
        }
        if add_file(cfg, cpath.as_ptr()) == 0 {
            return false;
        }
        if let Ok(build) =
            lib.get::<unsafe extern "C" fn(*mut c_void) -> i32>(b"FcConfigBuildFonts\0")
        {
            let _ = build(cfg);
        }
        true
    }
}

/// mpv yazı tipi bayrakları (okunaklı OSD + altyazı).
pub fn mpv_font_args(dir: &Path) -> Vec<String> {
    let d = dir.to_string_lossy().into_owned();
    vec![
        format!("--osd-fonts-dir={d}"),
        format!("--sub-fonts-dir={d}"),
        format!("--osd-font={FONT_STYLE}"),
        "--osd-font-size=38".to_string(),
        format!("--sub-font={FONT_STYLE}"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ensure_fonts_idempotent() {
        let a = ensure_fonts().expect("font yazılmalı");
        let target = a.join(FONT_FILE);
        assert!(target.exists(), "ttf diskte olmalı");
        assert!(
            target.metadata().map(|m| m.len()).unwrap_or(0) > 50_000,
            "ttf dolu olmalı"
        );
        let b = ensure_fonts().expect("ikinci çağrı da");
        assert_eq!(a, b);
        assert!(!FONT_STYLE.is_empty());
    }

    #[test]
    fn ui_font_registers_in_fontconfig() {
        assert!(register_ui_font(), "Sora fontconfig'e eklenmeli");
        assert!(FONT_STYLE.starts_with("Sora"));
    }

    #[test]
    fn font_args_shapes() {
        let args = mpv_font_args(Path::new("/tmp/x"));
        let joined = args.join(" ");
        assert!(joined.contains("--osd-fonts-dir=/tmp/x"), "{joined}");
        assert!(joined.contains("--sub-fonts-dir=/tmp/x"), "{joined}");
        assert!(
            joined.contains(&format!("--osd-font={FONT_STYLE}")),
            "{joined}"
        );
        assert!(joined.contains("--osd-font-size=38"), "{joined}");
        assert!(
            joined.contains(&format!("--sub-font={FONT_STYLE}")),
            "{joined}"
        );
    }
}
