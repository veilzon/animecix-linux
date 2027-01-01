# Geliştirme ve Yayın

[← README](../README.md)

## Kaynaktan derleme

Gerekli sistem bağımlılıkları:

- **Debian/Ubuntu:** `sudo apt install libgtk-4-dev libadwaita-1-dev libasound2-dev mpv libmpv-dev pkg-config build-essential cmake libclang-dev`
- **Fedora:** `sudo dnf install gtk4-devel libadwaita-devel alsa-lib-devel mpv mpv-libs-devel pkgconf-pkg-config gcc-c++ make cmake clang-devel`
- **Arch:** `sudo pacman -S gtk4 libadwaita alsa-lib mpv pkgconf base-devel cmake clang`

Testleri çalıştırmak için ayrıca `ffmpeg`, `xvfb` ve `xauth` gerekir.

Güncel stable Rust kurulu olmalı:

```bash
git clone https://github.com/veilzon/animecix-linux.git
cd animecix-linux
cargo build --release
./target/release/animecix
```

Release derlemesi CI ile aynı şekilde `cargo build --release --locked` ile yapılır.

## Geliştiriciler için derleme & yayın

Sürüm hazırlığı:

1. `VERSION`, `Cargo.toml` (yalnız ilk üç parça), `CHANGELOG.md` ve uygulama içi
   `changelog_items` metnini güncelle; ardından
   `python3 packaging/update-metainfo.py --write` ile Flatpak/AppStream
   metainfo sürümünü eşitle. 1.5.0'dan sonraki sürümler dört parçalıdır
   (ör. `1.5.0.0026`); dördüncü parça 1–4 haneli sayısal bir değerdir (`0001`–`9999`).
2. Testleri çalıştır:

   ```bash
   xvfb-run -a cargo test --release --bin animecix -- --test-threads=1
   cargo test --release --test refcell_guard --test next_episode
   python3 tests/skip_harness.py
   python3 tests/flatpak_updater.py
   ```

3. Tag’i oluştur ve gönder:

   ```bash
   git tag -a vX.Y.Z.W -m "AnimeciX vX.Y.Z.W"
   git push origin main vX.Y.Z.W
   ```

   Tag adı `VERSION` dosyasındaki değerle birebir aynı olmalıdır. Cargo sürümü
   yalnız ilk üç parçayı taşır. COPR derlemesi için
   `packaging/rpm/animecix.spec` içindeki `Version` alanını da aynı değere
   getirin.

4. AppImage release artefaktı CI'da üretilir; yerel deneme için
   `build_appimage.sh` kullanılabilir:
   - `.github/workflows/appimage.yml` her `main` push’unda Debian 12 tabanlı
     (glibc 2.36) ve minimal aria2’li AppImage’i üretip artifact olarak yükler.
   - `.github/workflows/release.yml` tag push’unda AppImage’i üretir ve taslak
     release’e ekler.

5. Taslak release’i kontrol edip yayınla:

   ```bash
   gh release edit vX.Y.Z.W --draft=false --latest
   ```

   `.github/workflows/package.yml` yayınlanan release’e deb/rpm paketlerini ekler.

Android APK’sı `v*` tag push’unda `.github/workflows/android.yml` ile CI’da
imzalanıp taslak release’e eklenir; imza anahtarı GitHub Actions secret’larından
gelir. Elle test için workflow `workflow_dispatch` ile de çalıştırılabilir.

### Ortam değişkenleri

Geliştirme, test ve hata ayıklama için kullanılabilecek değişkenler:

| Değişken | Etki |
|---|---|
| `ANIMECIX_CHANGELOG_PREVIEW=1` | Sürüm notlarını, daha önce görülmüş olsa bile açılışta zorla gösterir. |
| `ANIMECIX_PLAYER_NO_SHADE=1` | Gömülü oynatıcıdaki üst/alt karartma katmanını kapatır. |
| `ANIMECIX_BENCH=1` | API ve kapak isteklerinin sürelerini `[bench]` satırlarıyla stderr’e yazar. |
| `ANIMECIX_LIBMPV_PATH=/yol/libmpv.so.2` | Belirli bir libmpv dosyasını kullanmaya zorlar. |
| `ANIMECIX_STATE_DIR=/tmp/animecix-test` | `state.json` için farklı bir dizin kullanır (temiz profil testi). |
| `ANIMECIX_SMOKE_HOLD=5` | `--player-smoke` testinde videoyu 5 sn tutar; normal oynatıcıda kontrollerin otomatik gizlenmesini engeller. |
| `ANIMECIX_SMOKE_THEME=bordo` | `--player-smoke` teması: `koyu`, `bordo`, `orman`, `lacivert`, `mor`, `aurora`, `gunbatimi`, `neon`, `aurora_akisi`, `alacakaranlik`. |
| `ANIMECIX_SMOKE_HWDEC=auto` | `--player-smoke` donanım decode modu: `off` (varsayılan) veya `auto`. |
| `ANIMECIX_SMOKE_UPSCALE=hafif` | `--player-smoke` görüntü iyileştirme modu. |
| `ANIMECIX_SMOKE_SPEED=2` | `--player-smoke` oynatma hızı. |
| `ANIMECIX_SMOKE_PATIENCE=60` | `--player-smoke` kaynak sabrı (sn). |
| `ANIMECIX_SMOKE_EPISODE_COUNT=3` | `--player-smoke` bölüm çekmecesi deneyi. |
| `ANIMECIX_FAKE_INSTALL_KIND=deb` | Yalnız debug derlemede güncelleme akışındaki kurulum türünü taklit eder (`deb`, `rpm`, `arch`, `gentoo` veya `appimage`). |
| `ANIMECIX_FAKE_PKG_VERSION=1.2.3` | Yalnız debug derlemede kurulu paket sürümünü taklit eder. |
| `ANIMECIX_VAULT_URL=...` | İntro/outro kasa adresini geçici olarak değiştirir. |
| `ANIMECIX_VAULT_KEY` | Derleme anında gömülen 64 hex’lik kasa anahtarı; çalışma anında okunmaz. |
| `ANIMECIX_MINIMAL_ARIA2=1` | AppImage’ı yalnız HTTP/HTTPS destekli minimal aria2 ile üretir. |
| `MINIMAL_LIBMPV_DIR=/yol` | Paketlenecek minimal libmpv dizinini seçer. |

Örnekler:

```bash
ANIMECIX_CHANGELOG_PREVIEW=1 ./AnimeciX-x86_64.AppImage
ANIMECIX_LIBMPV_PATH=/tmp/libmpv.so.2 ./target/release/animecix
ANIMECIX_STATE_DIR=/tmp/animecix-test ./target/release/animecix
```

`build_appimage.sh` ayrıca `VERSION_BUMP=none|patch|minor|major`, `GITHUB_TOKEN` ve
`GITHUB_REPO` değişkenlerini kullanır. GTK/Mesa tarafında `GDK_BACKEND`,
`GSK_RENDERER`, `LIBGL_ALWAYS_SOFTWARE` ve `GTK_A11Y` standart olarak kullanılabilir.

### Tanı komutları

| Bayrak | Etki |
|---|---|
| `--check-libmpv` | libmpv bulunabilirliğini ve API sürümünü doğrular. |
| `--check-shaders` | Paketlenen Anime4K shader dosyalarını denetler. |
| `--check-icons` | Gömülü/sistem ikonlarının varlığını denetler. |
| `--player-smoke <video>` | Gömülü oynatıcıyı yerel bir videoyla açar; CI smoke testi. |
| `--goto <sayfa>` | Açılışta belirtilen sayfaya gider (ör. `--goto home`). |
