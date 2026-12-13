# VeilzonSubs Otomatik Warm Tasarımı

**Tarih:** 2026-12-13
**Durum:** Onaylandı (client token gömme)
**İlgili:** `src/veilzonsubs.rs`, `src/warm.rs`, `src/app/playback.rs`,
`build.rs`, `.github/workflows/*`, `~/kon/worker/src/index.js`

## Amaç

K-On! bölümü oynatma isteği geldiğinde istemci, worker'a otomatik `/warm`
isteği göndererek dosyayı Hugging Face'ten R2 hot cache'e taşısın. Böylece
ikinci oynatma/seek R2 üzerinden hızlı çalışsın. Warm isteği oynatmayı
bekletmeyecek. Son kullanıcı hiçbir env/config ayarı yapmadan çalışsın:
client token'ı paketlere derleme sırasında gömülecek.

## Kapsam

- Yalnızca worker host'u (`veilzonsubs.yasar-123-sevda.workers.dev`) ve
  `K-On!/...` biçimindeki seri klasörlü yollar.
- Oynatma isteği anında (`App::play`) fire-and-forget `/warm`.
- Oynatma açılmadan hemen önce (`play_candidates`) tek seferlik `/status`
  kontrolü; sonuç yalnızca loglanır.
- Ayrı **client warm token**: worker `/warm` için `CLIENT_WARM_TOKEN`
  kabul eder; `/admin/power` yalnızca mevcut `WARM_TOKEN` ile çalışır.
- Token önceliği: env > yerel config > derleme zamanında gömülü client token.
- İkinci oynatma/seek'te R2 kullanımı worker tarafından otomatik.
- AppImage, deb, rpm ve Arch paketleri client token'ı içerir.

## Kapsam Dışı

- Admin `WARM_TOKEN`'ı istemciye gömmek; bu token yalnızca worker
  secret'ında kalır.
- Warm tamamlanana kadar oynatmayı bekletmek veya yapay gecikme eklemek.
- İndirme yolunda warm tetiklemek.
- Worker'ın R2/HF mantığını değiştirmek; yalnızca `/warm` yetkilendirmesi
  ayrılır.
- `K-On-VVC/` gibi yeni klasörler için özel kod; yolu olan her seri klasörü
  aynı mekanizmayla çalışır.

## Kararlar

### 1. Ayrı modül

Yeni `src/warm.rs`: token çözümleme, URL üretme, HTTP isteği, durum logu ve
tekrar koruması. `src/veilzonsubs.rs` katalog/kaynak sorumluluğunda kalır.

### 2. Token önceliği

1. `VEILZON_CLIENT_WARM_TOKEN` ortam değişkeni (geliştirme/test override).
2. `~/.config/kon/client_warm.env` içindeki `CLIENT_WARM_TOKEN` satırı;
   yoksa `~/.config/kon/warm.env` içindeki `WARM_TOKEN` (yerel geliştirme,
   admin token'ı worker tarafından `/warm` için de kabul edilir).
3. Derleme zamanında gömülü `EMBEDDED_CLIENT_WARM_TOKEN` (son kullanıcı).

Dosya satırları `export KEY=value`, tek/çift tırnak ve yorum satırlarını
destekler. Değer yoksa/boşsa warm sessizce atlanır; oynatma etkilenmez.
Token her oynatmada yeniden okunur; dosya sonradan eklendiğinde uygulamayı
yeniden başlatmak gerekmez.

### 3. Derleme zamanı gömme

`build.rs`, `VEILZON_CLIENT_WARM_TOKEN` ortam değişkenini okur ve
`OUT_DIR/warm_token.rs` içine `EMBEDDED_CLIENT_WARM_TOKEN` sabitini yazar.
Değişken yoksa sabit boş olur; geliştirme derlemeleri env/config ile çalışır.
Release/package/arch CI işleri GitHub secret'ını bu değişkene geçirir.
Token kaynak koda veya git'e yazılmaz; yalnızca CI secret'ı ve binary'de
bulunur.

### 4. Worker yetkilendirmesi

`/warm`, `Authorization: Bearer` başlığını `CLIENT_WARM_TOKEN` **veya**
`WARM_TOKEN` ile kabul eder (ikincisi geriye dönük/yerel geliştirme içindir).
`/admin/power` yalnızca `WARM_TOKEN` ile çalışmaya devam eder. Böylece
paketlere gömülen client token'ı ele geçiren biri sandbox'ı başlatamaz;
yalnızca warm çağrısı yapabilir.

### 5. Ne zaman warm?

`App::play` içinde yerel indirme kontrolünden sonra, fansub listesi
çekilmeden önce. Böylece kullanıcı kaynak seçiciyle uğraşırken warm'ın
ilerleme şansı olur. Sentetik VeilzonSubs dalında da idempotent çağrı yapılır.

Aynı dosya için 10 dakikalık süreç içi cooldown: hızlı tekrar oynatmalarda
worker'a gereksiz kopyalama isteği gitmez. Cooldown dolunca yeniden denenir.

### 6. Durum kontrolü ve URL

Worker `/status` `{"cached": bool, "warming": bool, "progress": {...}}`
döndürür. Worker warm'ı 16 MB'lık parçalar halinde cron ile yapar; ilk
oynatma sırasında `progress` yüzdesi loglanır. İstemci hangi URL'yi
kullanacağını değiştirmez: hem R2 hem HF durumunda oynatma URL'si aynı
worker URL'sidir. Bu yüzden `/status` **gözlemseldir**; sonuç `[WARM]`
logunda `cached=true → R2` / `cached=false → HF` olarak görünür. Oynatma
akışı durum yanıtını beklemez.

### 7. İş parçacıkları ve hata davranışı

- `/warm` ve `/status` ayrı `std::thread` içinde çalışır; GTK ana iş
  parçacığını bloke etmez.
- HTTP zaman aşımı 15 sn; warm yanıtı zaten hızlıdır (worker kopyalamayı
  `ctx.waitUntil` ile arka planda yapar).
- Ağ/token hatası yalnızca `eprintln!` ile loglanır; kullanıcıya hata
  gösterilmez, oynatma devam eder.
- Token hiçbir log satırına yazılmaz; yalnızca `Authorization: Bearer`
  başlığında kullanılır.
- Eski `serveousercontent.com` URL'leri warm/status için kabul edilmez;
  geriye dönük oynatma davranışı değişmez.

### 8. Log biçimi

```
[WARM] K-On!/S2-03.mkv → cached=false warming=true (142 ms)
[WARM] K-On!/S2-03.mkv → cached=true size=1457520640 (61 ms)
[WARM] K-On!/S2-03.mkv → hata: HTTP 403 Forbidden (88 ms)
```

Token yoksa warm isteği loglanmaz (sessiz atlama); `/status` logu token'dan
bağımsızdır ve çalışmaya devam eder.

## Güvenlik

- Gömülü client token **gizli değildir**: binary'den çıkarılabilir. Bu yüzden
  yalnızca `/warm` için geçerlidir; `/admin/power` ve diğer admin işlemleri
  admin token'ına bağlı kalır.
- Client token'ı ele geçiren biri R2 hot cache'i doldurabilir; R2 kotası ve
  5 saatlik TTL bu etkiyi sınırlar. İleride worker tarafında IP/path bazlı
  rate limit eklenebilir.
- Token rotasyonu: worker `CLIENT_WARM_TOKEN` secret'ı değiştirilir, yeni
  sürüm yayınlanır. Eski sürümlerdeki token geçersiz olur.
- Token git'e, test fixture'ına, loga veya hata mesajına yazılmaz.
- Admin `WARM_TOKEN` yalnızca `~/.config/kon/warm.env` ve worker secret'ında
  kalır.

## Riskler

- İlk oynatma warm tamamlanmadan başlarsa HF'den gelir; bu beklenen
  davranıştır. İkinci oynatma/seek R2'yi görür.
- Worker'a aynı anda birden fazla warm isteği gidebilir; 10 dakikalık
  istemci cooldown'u bunu azaltır, worker tarafı yine de idempotenttir.
- Flatpak/sandbox içinde config dosyası görünmese de gömülü token sayesinde
  warm çalışır.
- Warm isteği, kullanıcı sonunda başka bir fansub seçse bile yapılmış olur;
  K-On arşivi küçük ve R2 TTL'i 5 saat olduğu için kabul edilebilir.
- Cloudflare deploy oturumu süresi dolmuşsa worker güncellemesi manuel
  login gerektirir; bu yapılana kadar eski worker yalnızca admin token'ını
  kabul eder.

## Doğrulama

- `warm` birim testleri: token önceliği (env > dosya > gömülü), dosya
  ayrıştırma, URL kodlama, worker/legacy yol ayrımı, JSON ayrıştırma,
  bearer başlığı, cooldown.
- Derleme testi: `VEILZON_CLIENT_WARM_TOKEN=test-client-token` ile derlenen
  binary'nin config'siz çalıştığında bu token'ı kullandığı doğrulanır.
- Worker testi: client token `/warm`'da 200, `/admin/power`'da 403; admin
  token ikisinde de 200.
- Gerçek uygulama smoke: geçici HOME'da config yokken S02 bölümü açılır;
  logda `/warm` süresi ve `cached` sonucu görülür; oynatma süresi warm
  yüzünden uzamaz.
- Paket testi: AppImage/deb/rpm/Arch içindeki binary'nin gömülü token ile
  çalıştığı doğrulanır.
- Token sızıntı kontrolü: git geçmişinde ve kaynak dosyalarda client/admin
  token değeri bulunmamalıdır; binary'de yalnızca client token bulunur.
