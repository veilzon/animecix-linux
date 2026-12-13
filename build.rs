//! Derleme zamanı sürüm enjeksiyonu.
//!
//! `Cargo.toml` semver olduğu için yalnız üç parça taşıyabilir. 1.5.0'dan
//! sonraki dört parçalı sürümler `VERSION` dosyasında tutulur ve çalışan
//! uygulamaya `ANIMECIX_VERSION` olarak gömülür. Böylece AppImage
//! güncelleyicisi kendi sürümünü doğru bilir ve sonsuz güncelleme döngüsü
//! oluşmaz.
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=VERSION");
    println!("cargo:rerun-if-env-changed=ANIMECIX_VERSION");

    let version = std::env::var("ANIMECIX_VERSION")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .or_else(|| {
            std::fs::read_to_string(Path::new("VERSION"))
                .ok()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        })
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());

    validate(&version);
    println!("cargo:rustc-env=ANIMECIX_VERSION={version}");

    write_warm_token();
}

/// Client warm token'ını derleme zamanında `OUT_DIR`'e gömer. Token yoksa
/// boş bırakır; çalışma zamanı env/config ile devam eder.
fn write_warm_token() {
    println!("cargo:rerun-if-env-changed=VEILZON_CLIENT_WARM_TOKEN");
    let token = std::env::var("VEILZON_CLIENT_WARM_TOKEN").unwrap_or_default();
    let token = token.trim();
    let escaped = token.replace('\\', "\\\\").replace('"', "\\\"");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    let path = Path::new(&out_dir).join("warm_token.rs");
    std::fs::write(
        path,
        format!("pub const EMBEDDED_CLIENT_WARM_TOKEN: &str = \"{escaped}\";\n"),
    )
    .expect("warm_token.rs yazılamadı");
}

fn validate(version: &str) {
    let parts: Vec<&str> = version.split('.').collect();
    let numeric = parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    if !numeric || !(3..=4).contains(&parts.len()) {
        panic!("VERSION/ANIMECIX_VERSION geçersiz: {version:?} (3 veya 4 sayısal parça)");
    }
    if parts.len() == 4 {
        let build = parts[3];
        let n: u32 = build.parse().unwrap_or(0);
        if build.len() > 4 || n == 0 || n > 9999 {
            panic!("4. sürüm parçası 1-4 haneli ve 1-9999 arası olmalı: {version:?}");
        }
    }
}
