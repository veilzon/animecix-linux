# VeilzonSubs Otomatik Warm + Gömülü Client Token Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** K-On! oynatılırken worker'a fire-and-forget `/warm` gönder; son kullanıcı hiçbir env/config ayarı yapmadan çalışsın diye ayrı **client** token'ı AppImage/deb/rpm/Arch paketlerine derleme sırasında göm. Admin `WARM_TOKEN` asla istemciye gömülmesin.

**Architecture:** `src/warm.rs` token'ı env > yerel config > derleme zamanı gömülü değer sırasıyla çözer; `/warm` ve `/status` isteklerini ayrı thread'lerde atar. `build.rs`, CI'daki `VEILZON_CLIENT_WARM_TOKEN` secret'ını `OUT_DIR/warm_token.rs` içine yazar. Worker `/warm` için `CLIENT_WARM_TOKEN` (ve geriye dönük `WARM_TOKEN`) kabul eder; `/admin/power` yalnızca `WARM_TOKEN` ile kalır.

**Tech Stack:** Rust 2021, reqwest (blocking + rustls), serde/serde_json, GTK4, GitHub Actions, Cloudflare Worker (wrangler), mevcut `veilzonsubs` modülü.

**Spec:** `docs/superpowers/specs/2026-12-13-veilzonsubs-warm-design.md`

## Global Constraints

- Admin `WARM_TOKEN` istemciye, git'e, test fixture'ına veya loga yazılmaz; yalnızca worker secret'ı ve `~/.config/kon/warm.env` içinde kalır.
- Client token kaynağı: `VEILZON_CLIENT_WARM_TOKEN` env > `~/.config/kon/client_warm.env` (`CLIENT_WARM_TOKEN`) > `~/.config/kon/warm.env` (`WARM_TOKEN`, yerel geliştirme) > derleme zamanı gömülü token.
- Client token yalnızca `/warm` için geçerlidir; `/admin/power` admin token'ı ister.
- Warm ve status istekleri GTK ana iş parçacığını bloke etmez; ayrı `std::thread`, 15 sn HTTP timeout.
- Yalnızca worker host'u ve en az bir klasör içeren yollar (`K-On!/S2-03.mkv`); `serveousercontent.com` legacy URL'lerinde warm/status yok.
- Aynı dosya için 10 dakikalık süreç içi cooldown.
- Log biçimi: `[WARM] <yol> → cached=<bool> warming=<bool> (<ms> ms)` veya hata; token loglanmaz.
- Sürüm: `VERSION` `1.5.0.0007`; `Cargo.toml` `1.5.0` kalır. Release/tag/push yalnızca patron onayından sonra.

## Review Focus

- **Admin token sızıntısı:** binary'de yalnızca client token bulunmalı; admin token `strings` ile bulunmamalı. Test: Task 6 `strings` kontrolü.
- **Client token'ın yetki aşımı:** client token `/admin/power`'da 403 almalı, `/warm`'da 200. Test: Task 5 curl kontrolü.
- **Config'siz son kullanıcı:** geçici HOME'da hiçbir `warm.env` yokken gömülü token ile warm çalışmalı. Test: Task 6 smoke.
- **Token yok/boş:** embedded token boşsa warm sessizce atlanmalı, oynatma çalışmalı. Test: `empty_token_is_none` + token'sız build smoke.
- **Hızlı tekrar oynatma:** 10 dk içinde ikinci `/warm` gitmemeli. Test: `second_play_within_cooldown_is_skipped`.
- **Legacy URL:** `serveousercontent.com` warm/status'a girmemeli, oynatma bozulmamalı. Test: `filename_comes_only_from_worker_series_paths`.

---

### Task 1: Token, URL, JSON yardımcıları

**Files:**
- Create: `src/warm.rs`
- Modify: `src/main.rs` (`mod warm;`)
- Test: `src/warm.rs` içindeki `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `pub fn parse_token(env_value: Option<&str>, file_contents: Option<&str>, embedded: Option<&str>) -> Option<String>`
  - `pub fn warm_url(filename: &str) -> Option<String>`
  - `pub fn status_url(filename: &str) -> Option<String>`
  - `pub fn filename_from_stream_url(url: &str) -> Option<String>`
  - `pub struct WarmResult { pub cached: bool, pub warming: bool, pub queued: bool, pub size: Option<u64>, pub progress: Option<WarmProgress> }`
  - `pub struct WarmProgress { pub part: u64, pub parts: u64, pub bytes: u64, pub total: u64 }`
  - `fn parse_response(body: &str) -> Result<WarmResult, String>`
  - `fn should_attempt(last: Option<Instant>, now: Instant) -> bool`
  - `pub const WARM_RETRY: Duration = Duration::from_secs(600)`

- [ ] **Step 1: Write the failing tests**

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_precedence_is_env_then_file_then_embedded() {
        assert_eq!(
            parse_token(Some("env-token"), Some("CLIENT_WARM_TOKEN=file-token"), Some("embedded")),
            Some("env-token".into())
        );
        assert_eq!(
            parse_token(None, Some("CLIENT_WARM_TOKEN=file-token"), Some("embedded")),
            Some("file-token".into())
        );
        assert_eq!(parse_token(None, None, Some("embedded")), Some("embedded".into()));
    }

    #[test]
    fn token_file_supports_export_comments_and_legacy_key() {
        let file = "# yorum\nexport CLIENT_WARM_TOKEN='client-token'\nWARM_TOKEN=admin-token\n";
        assert_eq!(parse_token(None, Some(file), None), Some("client-token".into()));
        assert_eq!(
            parse_token(None, Some("WARM_TOKEN=admin-token\n"), None),
            Some("admin-token".into())
        );
    }

    #[test]
    fn empty_values_fall_through_to_embedded() {
        assert_eq!(parse_token(Some("  "), Some("CLIENT_WARM_TOKEN=\n"), Some("embedded")), Some("embedded".into()));
        assert_eq!(parse_token(None, None, None), None);
    }

    #[test]
    fn warm_and_status_urls_encode_the_series_path() {
        let warm = Url::parse(&warm_url("K-On!/S2-03.mkv").unwrap()).unwrap();
        assert_eq!(warm.path(), "/warm");
        assert_eq!(
            warm.query_pairs().find(|(k, _)| k == "name").unwrap().1,
            "K-On!/S2-03.mkv"
        );
        assert_eq!(Url::parse(&status_url("K-On!/S2-03.mkv").unwrap()).unwrap().path(), "/status");
    }

    #[test]
    fn filename_comes_only_from_worker_series_paths() {
        let worker = format!("{BASE_URL}K-On%21/S2-03.mkv");
        assert_eq!(filename_from_stream_url(&worker).as_deref(), Some("K-On!/S2-03.mkv"));
        let plain = format!("{BASE_URL}K-On!/S2-03.mkv");
        assert_eq!(filename_from_stream_url(&plain).as_deref(), Some("K-On!/S2-03.mkv"));
        assert_eq!(
            filename_from_stream_url("https://veilzonsubs-con.serveousercontent.com/S2-03.mkv"),
            None
        );
        assert_eq!(filename_from_stream_url("https://example.com/K-On!/S2-03.mkv"), None);
    }

    #[test]
    fn parses_warm_and_status_payloads() {
        let warming = parse_response(r#"{"cached":false,"warming":true}"#).unwrap();
        assert!(!warming.cached && warming.warming);
        let cached = parse_response(r#"{"cached":true,"size":123}"#).unwrap();
        assert!(cached.cached && !cached.warming);
        assert_eq!(cached.size, Some(123));
        assert!(parse_response("not json").is_err());
    }

    #[test]
    fn warm_retries_only_after_cooldown() {
        let now = Instant::now();
        assert!(should_attempt(None, now));
        assert!(!should_attempt(Some(now - Duration::from_secs(60)), now));
        assert!(should_attempt(Some(now - WARM_RETRY - Duration::from_secs(1)), now));
    }
}
```

- [ ] **Step 2: Verify tests fail**

```bash
cargo test --bin animecix warm::tests -- --nocapture
```

Expected: derleme hatası; `warm` modülü/fonksiyonları yok.

- [ ] **Step 3: Implement the helpers**

`src/warm.rs`:
- `parse_token`: env doluysa onu; değilse dosya satırlarını tara (`#` yorum, `export ` öneki, `key=value`); `CLIENT_WARM_TOKEN` öncelikli, `WARM_TOKEN` fallback; dosya boşsa `embedded`. Değerleri `normalize_token` ile trim et, eşleşen tek/çift tırnağı soy, boşsa `None`.
- `warm_url`/`status_url`: `Url::parse(BASE_URL)?.join("warm"|"status")?` + `query_pairs_mut().append_pair("name", filename)`.
- `filename_from_stream_url`: host ve `port_or_known_default` `BASE_URL` ile aynı olmalı; `percent_decode_str(path)`, baştaki `/`leri at; boş veya `/` içermiyorsa `None`.
- `WarmPayload` (serde): `cached: bool`, `#[serde(default)] warming: bool`, `#[serde(default)] size: Option<u64>`; `parse_response` → `WarmResult`.
- `should_attempt`: son yoksa `true`; `now.saturating_duration_since(at) >= WARM_RETRY`.
- Importlar: `Duration`, `Instant`, `percent_decode_str`, `reqwest::Url`, `serde::Deserialize`, `BASE_URL`.

`src/main.rs`: `mod version;` sonrasına `mod warm;`.

- [ ] **Step 4: Verify tests pass**

```bash
cargo test --bin animecix warm::tests -- --nocapture
```

Expected: tüm testler geçer.

- [ ] **Step 5: Commit**

```bash
git add src/warm.rs src/main.rs
git commit -m "feat: add warm token and URL helpers"
```

---

### Task 2: Derleme zamanı client token gömme

**Files:**
- Modify: `build.rs`
- Modify: `src/warm.rs`
- Test: `src/warm.rs` (`embedded_token_comes_from_build_env`, `#[ignore]`)

**Interfaces:**
- Consumes: Task 1 `parse_token`.
- Produces:
  - `build.rs` generated `OUT_DIR/warm_token.rs`:
    `pub const EMBEDDED_CLIENT_WARM_TOKEN: &str = "...";`
  - `pub fn embedded_token() -> Option<&'static str>`

- [ ] **Step 1: Add the failing build-time test**

`src/warm.rs` test modülüne:

```rust
#[test]
#[ignore = "build-time token check; run with VEILZON_CLIENT_WARM_TOKEN=test-client-token"]
fn embedded_token_comes_from_build_env() {
    assert_eq!(embedded_token(), Some("test-client-token"));
}
```

- [ ] **Step 2: Verify it fails**

```bash
VEILZON_CLIENT_WARM_TOKEN=test-client-token \
  cargo test --release --bin animecix embedded_token_comes_from_build_env -- --ignored
```

Expected: derleme hatası; `embedded_token` yok.

- [ ] **Step 3: Implement build injection**

`build.rs` sonuna:
- `println!("cargo:rerun-if-env-changed=VEILZON_CLIENT_WARM_TOKEN");`
- `let token = std::env::var("VEILZON_CLIENT_WARM_TOKEN").unwrap_or_default();`
- `let token = token.trim();`
- `let out = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("warm_token.rs");`
- Token'daki `\` ve `"` karakterlerini kaçır; `pub const EMBEDDED_CLIENT_WARM_TOKEN: &str = "{token}";` yaz.
- Token yoksa boş string yaz (`""`).

`src/warm.rs` başına:
```rust
include!(concat!(env!("OUT_DIR"), "/warm_token.rs"));

pub fn embedded_token() -> Option<&'static str> {
    let token = EMBEDDED_CLIENT_WARM_TOKEN.trim();
    (!token.is_empty()).then_some(token)
}
```

- [ ] **Step 4: Verify build-time token**

```bash
VEILZON_CLIENT_WARM_TOKEN=test-client-token \
  cargo test --release --bin animecix embedded_token_comes_from_build_env -- --ignored
```

Expected: `1 passed`.

Ayrıca token'sız derlemenin boş kaldığını doğrula:

```bash
cargo test --release --bin animecix warm::tests -- --nocapture
```

Expected: tüm normal testler geçer; gömülü token boş olduğu için `warm_token` env/config'e düşer.

- [ ] **Step 5: Commit**

```bash
git add build.rs src/warm.rs
git commit -m "build: embed client warm token at compile time"
```

---

### Task 3: Warm/status HTTP isteği ve token çözümleme

**Files:**
- Modify: `src/warm.rs`
- Test: `src/warm.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Consumes: Task 1 helpers, Task 2 `embedded_token`.
- Produces:
  - `pub fn warm_token() -> Option<String>`
  - `fn warm_env_paths() -> Vec<PathBuf>`
  - `fn claim_attempt(filename: &str) -> bool`
  - `fn fetch_json(url: &str, token: Option<&str>) -> Result<WarmResult, String>`
  - `pub fn on_play(filename: &str)`
  - `pub fn log_cached_for_source(url: &str)`

- [ ] **Step 1: Write the failing HTTP tests**

Test modülüne:

```rust
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

fn mock_server(response: &'static str) -> (String, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let n = stream.read(&mut chunk).unwrap();
            buf.extend_from_slice(&chunk[..n]);
            if n == 0 || buf.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        write!(
            stream,
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
            response.len(),
            response
        )
        .unwrap();
        stream.flush().unwrap();
        String::from_utf8_lossy(&buf).into_owned()
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn warm_fetch_sends_bearer_and_parses_warming() {
    let (base, server) = mock_server(r#"{"cached":false,"warming":true}"#);
    let result = fetch_json(
        &format!("{base}/warm?name=K-On%21%2FS2-03.mkv"),
        Some("test-client-token"),
    )
    .unwrap();
    let request = server.join().unwrap();
    assert!(request
        .to_ascii_lowercase()
        .contains("authorization: bearer test-client-token"));
    assert!(!result.cached && result.warming);
}

#[test]
fn status_fetch_does_not_send_authorization() {
    let (base, server) = mock_server(r#"{"cached":true,"size":123}"#);
    let result =
        fetch_json(&format!("{base}/status?name=K-On%21%2FS2-03.mkv"), None).unwrap();
    let request = server.join().unwrap();
    assert!(!request.to_ascii_lowercase().contains("authorization:"));
    assert!(result.cached);
    assert_eq!(result.size, Some(123));
}

#[test]
fn second_play_within_cooldown_is_skipped() {
    let name = format!("K-On!/cooldown-{}.mkv", line!());
    assert!(claim_attempt(&name));
    assert!(!claim_attempt(&name));
}
```

- [ ] **Step 2: Verify tests fail**

```bash
cargo test --bin animecix warm::tests -- --nocapture
```

Expected: derleme hatası; `fetch_json` ve `claim_attempt` yok.

- [ ] **Step 3: Implement**

- `warm_env_paths`: `$HOME/.config/kon/client_warm.env`, sonra `$HOME/.config/kon/warm.env`.
- `warm_token`: `VEILZON_CLIENT_WARM_TOKEN` env (yoksa `VEILZON_WARM_TOKEN` legacy), ilk okunabilen dosya içeriği, `embedded_token()`; `parse_token(env, file, embedded)`.
- `claim_attempt`: `OnceLock<Mutex<HashMap<String, Instant>>>`, `should_attempt` ile 10 dk cooldown; kilit zehirlenirse `true`.
- `fetch_json`: `reqwest::blocking::Client::builder().timeout(Duration::from_secs(15))`; token varsa `.bearer_auth(token)`; başarısız HTTP'de `Err(format!("HTTP {status}: {}", body.trim()))`; başarılıysa `parse_response`.
- `on_play`: token yoksa sessizce dön; `claim_attempt`; thread içinde `warm_url`, `fetch_json`, log:
  - `[WARM] {filename} → cached={} warming={} size={:?} ({:.0} ms)`
  - hata: `[WARM] {filename} → hata: {error} ({:.0} ms)`
- `log_cached_for_source`: `filename_from_stream_url` yoksa dön; thread içinde `status_url`, `fetch_json(None)`, log:
  - `[WARM] {filename} → cached={} size={:?} ({:.0} ms)`
  - hata: `[WARM] {filename} → durum alınamadı: {error} ({:.0} ms)`

Token hiçbir log satırına yazılmaz.

- [ ] **Step 4: Verify tests pass**

```bash
cargo test --bin animecix warm::tests -- --nocapture
```

Expected: tüm testler geçer; mock sunucu sahte `test-client-token` kullanır.

- [ ] **Step 5: Commit**

```bash
git add src/warm.rs
git commit -m "feat: add fire-and-forget warm requests"
```

---

### Task 4: Oynatma akışına bağlama

**Files:**
- Modify: `src/app/playback.rs:24-50` (`App::play`)
- Modify: `src/app/playback.rs:262-285` (sentetik VeilzonSubs dalı)
- Modify: `src/app/playback.rs:1004-1016` (`App::play_candidates`)

**Interfaces:**
- Consumes: `crate::warm::on_play`, `crate::warm::log_cached_for_source`, `crate::veilzonsubs::filename_for_episode`.

- [ ] **Step 1: Early warm trigger in `App::play`**

Yerel indirme kontrolünden sonra, `let title = title.clone();` öncesi:

```rust
if let Some(filename) = crate::veilzonsubs::filename_for_episode(title, ep) {
    crate::warm::on_play(&filename);
}
```

- [ ] **Step 2: Idempotent trigger in the synthetic branch**

`play_with_fansub_inner` içindeki `TEMPLATE_ID` bloğunda, `self.busy(false);` öncesi:

```rust
if let Some(filename) = crate::veilzonsubs::filename_for_episode(title, ep) {
    crate::warm::on_play(&filename);
}
```

- [ ] **Step 3: Pre-playback status log**

`play_candidates` başında, `let gen = ...` öncesi:

```rust
if let Some(url) = candidates.first() {
    crate::warm::log_cached_for_source(url);
}
```

- [ ] **Step 4: Verify**

```bash
cargo check --bin animecix
cargo test --bin animecix warm::tests -- --nocapture
```

Expected: derleme ve testler geçer.

- [ ] **Step 5: Commit**

```bash
git add src/app/playback.rs
git commit -m "feat: warm VeilzonSubs sources on playback"
```

---

### Task 5: Worker client token + GitHub secret

**Files:**
- Modify: `/home/veilzon/kon/worker/src/index.js`
- Modify: `/home/veilzon/kon/README.md`
- Secret: `~/.config/kon/client_warm.env` (`CLIENT_WARM_TOKEN`)

**Interfaces:**
- Worker `/warm`: `Authorization: Bearer <CLIENT_WARM_TOKEN>` **veya** `<WARM_TOKEN>`.
- Worker `/admin/power`: yalnızca `<WARM_TOKEN>`.
- GitHub secret: `VEILZON_CLIENT_WARM_TOKEN`.

- [ ] **Step 1: Add `authorizedWarm`**

`src/index.js` içinde `authorized` yanına:

```js
function authorizedWarm(request, env) {
  const auth = request.headers.get("authorization") || "";
  return [env.CLIENT_WARM_TOKEN, env.WARM_TOKEN].some(
    (token) => token && auth === `Bearer ${token}`
  );
}
```

`warmEndpoint` içindeki `authorized(...)` çağrısını `authorizedWarm(...)` yap. `/admin/power` `authorized(...)` olarak kalsın.

- [ ] **Step 2: Update worker README**

`/warm` satırına "client token veya admin token" notu; `/admin/power` için yalnızca admin token yaz.

- [ ] **Step 3: Set secrets**

Client token değerini ekrana yazdırmadan:

```bash
tok=$(sed -n 's/^CLIENT_WARM_TOKEN=//p' "$HOME/.config/kon/client_warm.env")
test -n "$tok"
printf '%s' "$tok" | (cd /home/veilzon/kon/worker && npx wrangler secret put CLIENT_WARM_TOKEN)
gh secret set VEILZON_CLIENT_WARM_TOKEN --body "$tok"
unset tok
```

Expected: wrangler secret başarılı; `gh secret set` başarılı. Wrangler oturumu süresi dolmuşsa `npx wrangler login` gerekir; bu durumda dur ve patrondan login iste.

- [ ] **Step 4: Deploy**

```bash
cd /home/veilzon/kon/worker
npx wrangler deploy
```

Expected: `veilzonsubs` deploy edilir.

- [ ] **Step 5: Verify authorization**

Token'ları yazdırmadan:

```bash
base='https://veilzonsubs.yasar-123-sevda.workers.dev'
client=$(sed -n 's/^CLIENT_WARM_TOKEN=//p' "$HOME/.config/kon/client_warm.env")
admin=$(sed -n 's/^WARM_TOKEN=//p' "$HOME/.config/kon/warm.env")
printf 'client warm: '
curl -s -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $client" --get --data-urlencode 'name=K-On!/S2-03.mkv' "$base/warm"
printf 'client admin: '
curl -s -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $client" "$base/admin/power"
printf 'admin warm: '
curl -s -o /dev/null -w '%{http_code}\n' -H "Authorization: Bearer $admin" --get --data-urlencode 'name=K-On!/S2-03.mkv' "$base/warm"
unset client admin
```

Expected: `client warm: 200`, `client admin: 403`, `admin warm: 200`.

- [ ] **Step 6: Commit worker code**

Worker dizini git deposu değilse commit yok; değişikliği not et. Client reposunda bu görev için commit yok.

---

### Task 6: CI secret, sürüm ve paketleme

**Files:**
- Modify: `.github/workflows/release.yml`
- Modify: `.github/workflows/package.yml`
- Modify: `.github/workflows/arch.yml`
- Modify: `.github/workflows/appimage.yml`
- Modify: `VERSION`, `README.md`, `CHANGELOG.md`

- [ ] **Step 1: Bump version**

`VERSION` → `1.5.0.0007`. `Cargo.toml` `1.5.0` kalır.

- [ ] **Step 2: Pass the secret to all package builds**

Her iş akışının build job'una (`release.yml` `build`, `package.yml` `derle`, `arch.yml` `arch`, `appimage.yml` `build`) job seviyesinde ekle:

```yaml
env:
  VEILZON_CLIENT_WARM_TOKEN: ${{ secrets.VEILZON_CLIENT_WARM_TOKEN }}
```

Not: `release.yml` ve `package.yml` job'larında zaten `env` varsa birleştir; `GH_TOKEN` gibi mevcut anahtarları koru.

- [ ] **Step 3: Update docs**

README VeilzonSubs maddesine: "Client warm token paketlere derleme sırasında gömülür; son kullanıcı ayar yapmaz. Admin token gömülmez." CHANGELOG'a `1.5.0.0007` bölümü ekle.

- [ ] **Step 4: Verify YAML**

```bash
python3 - <<'PY'
import yaml, pathlib
for p in pathlib.Path('.github/workflows').glob('*.yml'):
    yaml.safe_load(p.read_text())
print('yaml ok')
PY
```

Expected: `yaml ok`.

- [ ] **Step 5: Commit**

```bash
git add .github/workflows/release.yml .github/workflows/package.yml .github/workflows/arch.yml .github/workflows/appimage.yml VERSION README.md CHANGELOG.md
git commit -m "release: embed client warm token in packages"
```

---

### Task 7: Uçtan uca doğrulama ve release kapısı

**Files:**
- No source changes.
- Geçici dizin: `/tmp/opencode/warm-embedded-smoke/`

- [ ] **Step 1: Build with the embedded client token**

Token'ı ekrana yazdırmadan:

```bash
tok=$(sed -n 's/^CLIENT_WARM_TOKEN=//p' "$HOME/.config/kon/client_warm.env")
test -n "$tok"
VEILZON_CLIENT_WARM_TOKEN="$tok" cargo build --release --locked
unset tok
```

Expected: `target/release/animecix` oluşur.

- [ ] **Step 2: Verify token separation in the binary**

```bash
client=$(sed -n 's/^CLIENT_WARM_TOKEN=//p' "$HOME/.config/kon/client_warm.env")
admin=$(sed -n 's/^WARM_TOKEN=//p' "$HOME/.config/kon/warm.env")
if strings target/release/animecix | grep -qF "$client"; then echo 'client-embedded'; else echo 'client-MISSING'; fi
if strings target/release/animecix | grep -qF "$admin"; then echo 'ADMIN-LEAK'; else echo 'admin-not-embedded'; fi
unset client admin
```

Expected: `client-embedded` ve `admin-not-embedded`.

- [ ] **Step 3: Smoke with an empty HOME (no config)**

```bash
rm -rf /tmp/opencode/warm-embedded-smoke
mkdir -p /tmp/opencode/warm-embedded-smoke/home
timeout 90 xvfb-run -a -s "-screen 0 1280x900x24" \
  dbus-run-session -- env HOME=/tmp/opencode/warm-embedded-smoke/home \
  ANIMECIX_STATE_DIR=/tmp/opencode/warm-embedded-smoke/home/state \
  ANIMECIX_SMOKE_HOLD=10 ANIMECIX_SMOKE_PATIENCE=60 \
  target/release/animecix --player-smoke \
  'https://veilzonsubs.yasar-123-sevda.workers.dev/K-On%21/S2-03.mkv' \
  > /tmp/opencode/warm-embedded-smoke/player.log 2>&1
grep -E '\[WARM\]|PLAYER_SMOKE_READY|video hazır|403' /tmp/opencode/warm-embedded-smoke/player.log
```

Expected: `[WARM] ... warming=...` satırı 403 içermez; `PLAYER_SMOKE_READY` ve `video hazır` vardır.

Not: `--player-smoke` doğrudan `player_smoke::run` çağırır ve `App::play`'i
atlar; bu yüzden `/warm` istemez. Gömülü token'ı worker'a karşı doğrulamak
için ignored ağ testini çalıştır:

```bash
tok=$(sed -n 's/^CLIENT_WARM_TOKEN=//p' "$HOME/.config/kon/client_warm.env")
VEILZON_CLIENT_WARM_TOKEN="$tok" HOME=/tmp/opencode/warm-embedded-smoke/home \
  cargo test --release --bin animecix embedded_token_reaches_worker -- --ignored
unset tok
```

Expected: `1 passed`; test `embedded_token()` ile `/warm` çağırır ve
`cached || warming || queued` görür.

- [ ] **Step 4: Build the AppImage with the embedded token and smoke it**

```bash
tok=$(sed -n 's/^CLIENT_WARM_TOKEN=//p' "$HOME/.config/kon/client_warm.env")
VEILZON_CLIENT_WARM_TOKEN="$tok" VERSION_BUMP=none bash build_appimage.sh
unset tok
```

Expected: `AnimeciX-x86_64.AppImage` oluşur. Boş HOME ile `--player-smoke` çalıştır; logda `[WARM]` ve `PLAYER_SMOKE_READY` görülür.

- [ ] **Step 5: Full gate**

```bash
cargo fmt --all -- --check
cargo clippy --release --all-targets --message-format=short
xvfb-run -a cargo test --release --bin animecix -- --test-threads=1
```

Expected: format temiz, clippy 0, tüm testler geçer.

- [ ] **Step 6: Release gate**

**DUR.** `git push`, tag, GitHub release veya paket yayınlama için patrondan onay al. Onay gelirse:

```bash
git push origin HEAD:main
git tag -a v1.5.0.0007 -m "AnimeciX v1.5.0.0007"
git push origin v1.5.0.0007
```

Ardından CI AppImage/deb/rpm/Arch paketlerini üretir; taslak release yayınlanır. Paketlerde `strings` ile client token'ın varlığını, admin token'ın yokluğunu doğrula.

---

## Self-Review

**Spec coverage:** Client token gömme (Task 2 + 6), ayrı worker yetkilendirmesi (Task 5), token önceliği (Task 1 + 3), fire-and-forget `/warm` (Task 3 + 4), `/status` logu (Task 3 + 4), cooldown (Task 1 + 3), legacy URL (Task 1), paketler (Task 6 + 7), güvenlik doğrulaması (Task 5 + 7) eşlendi. Admin token gömme kapsam dışı.

**Type consistency:** `parse_token` üç parametreli; `embedded_token`, `warm_token`, `fetch_json`, `on_play`, `log_cached_for_source`, `claim_attempt` adları tüm görevlerde aynı. `WARM_RETRY` Task 1'de tanımlanıp Task 3'te kullanılıyor.

**Review Focus tests:** Admin sızıntısı → Task 7 Step 2; client yetki aşımı → Task 5 Step 5; config'siz kullanıcı → Task 7 Step 3; token yok → `empty_values_fall_through_to_embedded` + token'sız build; hızlı tekrar → `second_play_within_cooldown_is_skipped`; legacy URL → `filename_comes_only_from_worker_series_paths`.

**Proportion:** Plan imzaları, testleri ve kritik değerleri sabitliyor; uygulama gövdelerini yazmıyor.
