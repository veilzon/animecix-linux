# AnimeciX Linux

[![Web](https://img.shields.io/badge/Web-veilzon.github.io%2Fanimecix--linux-0969da?style=flat-square)](https://veilzon.github.io/animecix-linux/)
[![Releases](https://img.shields.io/github/v/release/veilzon/animecix-linux?style=flat-square)](https://github.com/veilzon/animecix-linux/releases/latest)
[![License: MIT](https://img.shields.io/github/license/veilzon/animecix-linux?style=flat-square)](LICENSE)

<img src="assets/hicolor/256x256/apps/tr.com.animecix.png" align="right" width="96" height="96" alt="AnimeciX">

**Linux için GTK4/libadwaita ile yazılmış anime, dizi ve film izleme masaüstü istemcisi.**

**Flatpak** (önerilen), **.deb/.rpm** paketleri veya tek dosyalık taşınabilir
**AppImage** olarak dağıtılır. Flatpak kendi depomuzdan kurulur; güncellemeler uygulama içinden
denetlenir ve `flatpak update` ile de yapılabilir. Flatpak kendi libmpv'sini taşır; AppImage
libmpv'yi paket içinde getirir, deb/rpm sistemdeki libmpv'yi (`mpv` paketi) ve GTK4/libadwaita'yı kullanır.
Harici mpv oynatıcısı Ayarlar'dan isteğe bağlı seçilebilir.
Sürüm notları için [CHANGELOG.md](CHANGELOG.md).

> ⚠️ Bu uygulama **gayriresmî** ve eğitim/kişisel kullanım amaçlıdır; herkese açık bir API
> kullanır. Hizmet sağlayıcıya zarar vermeden, kendi sorumluluğunuzda kullanın.

---

## Özellikler

- **Yan menü**: Ana Sayfa, Keşfet, Favoriler, Maraton, Geçmiş, İstatistikler, Takvim, Haberler, İndirilenler, Ayarlar ve Kısayollar tek tıkla; daraltınca sadece simgeler kalır
- **Ana sayfa**: tam genişlikte öne çıkan (hero) öneri, iskelet yükleme, kaldığın bölümler (Devam rafı, sayfalanmaz) ve sayfalı raflar
- **Keşfet / Takvim / Haberler**: tür-sıralama filtreli katalog, ad/alternatif ad/bölüm aramalı ve takip edilebilir yayın takvimi, uygulama içi haberler (yazı boyu ayarlanabilir)
- **8 koyu tema**: Koyu, Bordo, Orman, Lacivert, Mor, Aurora, Gün Batımı, Neon; karşılama ekranında canlı önizleme
- **Hızlı arama**: ana sayfadaki öne çıkan alanın üstündeki arama çubuğu Enter ile sonuç penceresi açar; bölüm ekranında hızlı bölüm arama
- **Oynatıcı**: Gömülü libmpv oynatıcı (varsayılan, Lowell benzeri kontroller, şarkı kartları) veya Ayarlar'dan harici mpv; otomatik tam ekran, resmi intro/outro atlama (`s`/`e`), çalan şarkı bilgisi ve Shift+M ile tarayıcıda açma, `n`/`p` ile önceki/sonraki bölüm (otomatik geçiş ayarı da var), kaynak/fansub seçici ve kalite ölçümü; indirilmiş bölümlerde de intro/outro atlama çalışır
- **Oynatma geri bildirimi**: Önbellek doluluk çubuğu, oynatma butonunda yükleme dönengeci ve seek sırasında görsel geri bildirim; otomatik sonraki bölümle birlikte outro'yu atlama
- **Birlikte İzle**: Gömülü oynatıcıda en fazla 4 kişilik senkron oda; host oynatmayı yönetir, misafir oynatma kontrolleri kilitlenir. Yggdrasil (`yggstack`) üzerinden NAT arkasından bağlantı, oda sohbeti ve `V` ile bas-konuş ses; hesap gerekmez
- **Takip**: Favoriler, sürükle-bırak sıralamalı Maraton, izleme Geçmişi, kaldığın yerden devam; izlendi işaretlenen bölümün ilerleme çubuğu anında dolar
- **Yayın Takibi**: Takvim yalnızca yayın programını gösterir; bildirim kararı takip edilen yapımların **bölüm listesi** üzerinden verilir (15 dk önbellek, **Bölümleri Yenile** düğmesi ve yeni bölümde otomatik tazeleme). Uygulama açıkken uygulama içi toast, kapalıyken hafif `animecix-calendar` arka plan takipçisi (sistem bildirimi); kaçırılan bildirim uygulama açılınca bir kez gösterilir
- **İstatistikler**: anime/bölüm/süre özeti, en çok izlenenler, sezon dağılımı ve son 8 haftanın izleme ritmi; filmler bölüm sayılmaz, ayrı film sayısı gösterilir
- **Discord Rich Presence**: Discord'da “Watching” olarak görünür; anime kapağı, bölüm bilgisi, AnimeciX indirme bağlantısı ve Discord üzerinden Birlikte İzle'ye katılma desteklenir. Oda aktifken profil kartında **Katıl** düğmesi görünür; misafir uygulaması kapalıysa bile join bağlantısı uygulamayı açar. RPC soketleri (`discord-ipc-*`) istemciden bağımsız otomatik bulunur; listeden seçilebilir veya elle yol girilebilir. Varsayılan açık, Ayarlar → Discord'dan kapatılabilir. Discord, özel butonlarla join secret'ı aynı anda kabul etmediği için oda aktifken indirme bağlantısı RPC kartındaki büyük görsel/metin üzerinden açılır
- **Klipler**: Ana sayfada topluluğun paylaştığı 9:16 klipler için yatay raf; spoiler klipler bulanık/kapalı açılır, karta tıklayınca uygulama içi oynatıcıda klip aralığı oynatılır (geçmiş/ilerleme kaydı oluşturmaz)
- **VeilzonSubs kaynağı**: K-On! OVA ve K-On!! bölümleri oynatılırken kaynak/fansub seçicide **VeilzonSubs** görünür; sabit HTTP yönlendiricisi üzerinden 1080p HEVC, Japonca ses ve gömülü Türkçe ASS altyazı açılır. Oynatma isteğinde worker'a fire-and-forget `/warm` gönderilir; client token paketlere derleme sırasında gömülüdür, son kullanıcı ayar yapmaz.
- **İndirme yöneticisi**: bölüm ve film indirme, kaldığı yerden devam, toplu indirme; indirilen bölümler listede işaretlenir, sağ tıkla indirilebilir ve normal oynatmada yerel dosyadan öncelikli açılır
- **Bellek toparlama**: Harici mpv oturumu kapandıktan sonra kapak ve geçici önbellek belleği toparlanır
- **Yerel mod**: Hesap/giriş özellikleri bu derlemede kapalı; favoriler, geçmiş ve izleme ilerlemesi cihazda saklanır
- **Akıllı kaynak seçimi**: Tau aynalarında en iyi kalite seçilir; diğer kaynaklarda ilk çalışan kullanılır. Ölü kaynak elenir, açılmayan kaynakta sonrakine geçilir; manuel kaynak seçimi vardır.
- **Flatpak**: kendi Flatpak depomuzdan tek komutla kurulum; güncellemeler uygulama içinden denetlenir
- **Otomatik güncelleme**: AppImage, .deb, .rpm ve Flatpak kurulumları başlatmada yeni sürümü denetler, tek tıkla günceller (yetki istenir); GitHub indirmeleri paralel parçalarla hızlandırılır
- **Kurulum sihirbazı**: bağımlılık kontrolü ve masaüstü başlatıcı kurulumu
- **Arayüz ölçeği**: %100–%125 arası serbest değer, anında uygulanır
- **Ayarlar**: tema, donanım hızlandırma, kısayollar, haber yazı boyu, indirme klasörü, Discord RPC, yayın takibi, masaüstü başlatıcı, veri dışa/içe aktarma, önceki yedeklere dönüş
- **Hızlı yükleme**: HTTP/2 multiplexing ve bağlantı havuzu (keep-alive);
  kapak görselleri paralel (3 worker) indirilir

---

## Yayın Takibi

Takvim sayfasındaki arama kutusu başlığı, alternatif adları, bölüm adını ve
`S01E07` biçimini birlikte arar. Satırdaki zil düğmesi yapımı takibe alır;
takip edilen yapımlarda düğme onay ikonuna döner.

- Uygulama açık ve pencere aktifken yeni bölüm **uygulama içi toast** ile bildirilir.
- Bölüm listesi en fazla 15 dakika önbellekte tutulur; **Bölümleri Yenile**
  düğmesi önbelleği atlayıp listeyi hemen tazeler. Yeni bölüm algılandığında
  açık olan bölüm sayfası da otomatik yenilenir.
- **Ayarlar → Yayın Takibi → Uygulama Kapalıyken Bildir** açıksa hafif
  `animecix-calendar` takipçisi oturum açılışında başlar, takip edilen
  yapımların bölüm listesini denetler ve yeni bölümleri masaüstü bildirimiyle
  (`notify-send` veya DBus) haber verir.
- Bildirim gönderilemezse (ekran kilitli, oturum yok, bildirim servisi kapalı)
  kayıt `pending` kalır ve sonraki kontrollerde tekrar denenir. Aynı bölüm bir
  kez bildirilir; ilk takipte geçmiş bölümler toplu bildirilmez.
- Bir yapımı takipten çıkarmak o yapımın bekleyen bildirimlerini iptal eder.
  Ana anahtarı kapatmak veya uygulamayı kaldırmak autostart girdisini de
  temizler. Durum ve **Şimdi Kontrol Et** aynı ayar grubundadır.
- Flatpak'ta otomatik başlatma portal desteği gerektirdiği için kapalıdır;
  uygulama açıkken bildirim çalışır.

Takip verisi `~/.local/share/animecix/follow/` altında (`follows.json`,
`ledger.json`) tutulur. Masaüstü otomatik başlatma girdisi yalnız sen
açtığında yazılır: `~/.config/autostart/tr.com.animecix.calendar.desktop`.

---

## Birlikte İzle

Gömülü oynatıcıdaki **Birlikte İzle** düğmesiyle en fazla 4 kişilik oda
kurulur. Oda kodu 10 dakika geçerlidir; kodu yalnızca davet ettiğin kişilere
gönder. Katılmak için hesap açmak gerekmez.

- **Host otoritesi**: Oynat/duraklat, seek ve bölüm geçişlerini host yönetir.
  Misafirlerde oynatma kontrolleri kilitlidir; oynatıcı host'un konumuna
  otomatik hizalanır. Host oynatıcıyı kapatınca misafirlerdeki oynatıcı da
  kapanır. Host buffer veya seek için beklemez; yavaş misafir güncel konuma
  atlar.
- **Mesh**: Yggdrasil (`yggstack`) üzerinden host ve misafirler birbirine
  doğrudan bağlanır. Video akışı ağdan geçmez; yalnızca senkron, sohbet ve
  bas-konuş ses taşınır. `yggstack` paketlerin içinde gelir; yardımcı
  çalışmazsa aynı yerel ağda doğrudan TCP kullanılır.
- **Sohbet**: Oyuncu üst barındaki **Sohbet** düğmesi oda sohbetini açar.
- **Ses**: `V` tuşunu basılı tutarak konuş. Ses 16 kHz mono PCM olarak
  iletilir; yankı engelleme yoktur, kulaklık önerilir.

---

## Ekran Görüntüleri

_ekran görüntüleri her zaman güncel olmayabilir._

<p align="center">

<div align="center">

| | |
|:---:|:---:|
| <img src="screenshots/anasayfa.png" width="100%" alt="Ana Sayfa"> | <img src="screenshots/bölümler.png" width="100%" alt="Bölümler"> |
| **Ana Sayfa** | **Bölümler** |
| <img src="screenshots/keşfet.png" width="100%" alt="Keşfet"> | <img src="screenshots/film.png" width="100%" alt="Film"> |
| **Keşfet** | **Film** |
| <img src="screenshots/favoriler.png" width="100%" alt="Favoriler"> | <img src="screenshots/maraton.png" width="100%" alt="İzleme Maratonu"> |
| **Favoriler** | **İzleme Maratonu** |
| <img src="screenshots/geçmiş.png" width="100%" alt="Geçmiş"> | <img src="screenshots/istatistikler.png" width="100%" alt="İstatistikler"> |
| **Geçmiş** | **İstatistikler** |
| <img src="screenshots/takvim.png" width="100%" alt="Yayın Takvimi"> | <img src="screenshots/haberler.png" width="100%" alt="Haberler"> |
| **Yayın Takvimi** | **Haberler** |
| <img src="screenshots/indirilenler.png" width="100%" alt="İndirilenler"> | <img src="screenshots/ayarlar.png" width="100%" alt="Ayarlar"> |
| **İndirilenler** | **Ayarlar** |
| <img src="screenshots/kısayollar.png" width="100%" alt="Kısayollar"> | |
| **Kısayollar (F1)** | |

</div>

---

## Kurulum

### Flatpak (önerilen)

Flatpak kuruluysa tek komutla kur:

```bash
flatpak install --from https://veilzon.github.io/animecix-flatpak/animecix.flatpakref
```

Flatpak uygulamayı kendi depomuzdan kurar; yalnızca GNOME runtime'ı Flathub'dan
gelir. Uygulama açılışta güncellemeyi denetler; manuel güncelleme:

```bash
flatpak update io.github.veilzon.AnimeciX
```

Kaldırma:

```bash
flatpak uninstall io.github.veilzon.AnimeciX
```

### AppImage

1. [Releases](https://github.com/veilzon/animecix-linux/releases) sayfasından `AnimeciX-x86_64.AppImage` dosyasını indirin.
2. Çalıştırılabilir yapın ve açın:

   ```bash
   chmod +x AnimeciX-x86_64.AppImage
   ./AnimeciX-x86_64.AppImage
   ```

AppImage tek dosyadır; sistemde GTK4 ve libadwaita varsa ek kurulum gerektirmez.
libmpv ve bağımlılıkları paketin içinde gelir. Minimal aria2 de paket içindedir; ayrıca
`aria2` kurmana gerek yoktur. Harici mpv kullanmak istersen sistemde `mpv` bulunmalıdır.
İstersen masaüstü başlatıcısını **Ayarlar → Masaüstü Başlatıcısını Sistemime Kur** ile ekleyebilirsin.

### Debian / Ubuntu (.deb)

[Releases](https://github.com/veilzon/animecix-linux/releases/latest) sayfasından
`animecix_1.5.0.0009_amd64.deb` dosyasını indir veya doğrudan:

[**animecix_1.5.0.0009_amd64.deb**](https://github.com/veilzon/animecix-linux/releases/download/v1.5.0.0009/animecix_1.5.0.0009_amd64.deb)

```bash
sudo apt install ./animecix_1.5.0.0009_amd64.deb
```

Debian 12+ ve Ubuntu 24.04+ içindir. `mpv`, `libmpv2`, `libgtk-4-1`, `libadwaita-1-0` ve `aria2`
bağımlılıkları apt tarafından kurulur. Güncellemeler uygulama içinden yapılır;
doğrudan `.deb` dosyasıyla kurulumda `sudo apt upgrade` bu dosyayı güncellemez.

### Fedora / RPM

#### COPR (önerilen)

```bash
sudo dnf copr enable veilzon/animecix
sudo dnf install animecix
```

Güncelleme:

```bash
sudo dnf upgrade animecix
```

> `mpv` RPM Fusion deposunda bulunur. Kurulu değilse önce RPM Fusion'ı ekleyin:
> ```bash
> sudo dnf install https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm
> ```

#### Doğrudan RPM

[Releases](https://github.com/veilzon/animecix-linux/releases/latest) sayfasından
`animecix-1.5.0.0009-1.fc40.x86_64.rpm` dosyasını indir veya doğrudan:

[**animecix-1.5.0.0009-1.fc40.x86_64.rpm**](https://github.com/veilzon/animecix-linux/releases/download/v1.5.0.0009/animecix-1.5.0.0009-1.fc40.x86_64.rpm)

```bash
sudo dnf install ./animecix-1.5.0.0009-1.fc40.x86_64.rpm
```

Fedora 40+ içindir. `mpv`, `mpv-libs`, `libglvnd-gles`, `gtk4`, `libadwaita` ve `aria2`
bağımlılıkları dnf tarafından kurulur. Güncellemeler uygulama içinden yapılır; doğrudan `.rpm` dosyasıyla kurulumda
`sudo dnf upgrade` bu dosyayı güncellemez. COPR kurulumunda `sudo dnf upgrade animecix`
kullanılabilir.

### Arch Linux

Kendi imzalı pacman depomuz (AUR gerekmez). Tek komut:

```bash
curl -fsSL https://veilzon.github.io/animecix-arch/install.sh -o /tmp/animecix-install.sh
sudo bash /tmp/animecix-install.sh
```

Manuel kurulum:

```bash
curl -fsSL https://veilzon.github.io/animecix-arch/animecix.gpg -o /tmp/animecix.gpg
sudo pacman-key --add /tmp/animecix.gpg
sudo pacman-key --lsign-key 2B2361F1C5D588EF

# /etc/pacman.conf
[animecix]
SigLevel = Required DatabaseOptional
Server = https://veilzon.github.io/animecix-arch/$arch

sudo pacman -Syu
sudo pacman -S animecix
```

Güncelleme: Uygulama içi denetim pacman deposunu kullanır; terminalden
`sudo pacman -Syu` de kullanılabilir.

Arch paketi `mpv` bağımlılığını kullanır; bu paket gömülü oynatıcı için libmpv'yi de
sağlar. Arch paket derlemeleri ayrı CI deposunda test edilir.

### Gentoo

Kendi overlay'imizden kaynaktan derlenir:

```bash
sudo eselect repository add animecix git https://github.com/veilzon/animecix-gentoo.git
sudo emaint sync -r animecix
sudo mkdir -p /etc/portage/package.accept_keywords
echo 'media-video/animecix ~amd64' | sudo tee /etc/portage/package.accept_keywords/animecix
sudo emerge -av media-video/animecix
```

Paket `~amd64` olarak işaretlidir. `mpv[libmpv]`, GTK4 ve libadwaita
bağımlılıkları Portage tarafından kurulur.

### Sistem gereksinimleri

- **Ortak:** x86_64 Linux (Wayland veya X11) ve internet bağlantısı.
- **Flatpak:** Flatpak kurulu olmalı; GNOME runtime'ı Flathub'dan otomatik gelir.
- **AppImage:** glibc ≥ 2.36, GTK ≥ 4.8 ve libadwaita ≥ 1.2. Gömülü oynatıcı için
  libmpv paket içinde gelir; harici mpv isteğe bağlıdır.
  `libfuse.so.2` yoksa `./AnimeciX-x86_64.AppImage --appimage-extract-and-run` kullan.
- **.deb:** Debian 12+ / Ubuntu 24.04+; bağımlılıklar apt tarafından kurulur.
- **.rpm:** Fedora 40+; bağımlılıklar dnf tarafından kurulur.

AppImage için dağıtım paketleri:

```bash
# Debian/Ubuntu (libfuse2 adı sürüme göre libfuse2t64 olabilir)
sudo apt install libgtk-4-1 libadwaita-1-0 libfuse2

# Fedora
sudo dnf install gtk4 libadwaita fuse-libs

# Arch
sudo pacman -S gtk4 libadwaita fuse2
```

> Tüm sürümler ve eski paketler: [Releases](https://github.com/veilzon/animecix-linux/releases).

### Oynatıcı

Varsayılan olarak video **uygulama içinde** libmpv + GtkGLArea ile açılır; ayrı bir mpv
penceresi oluşmaz. **Ayarlar → Gömülü Oynatıcı** kapatılırsa eskisi gibi harici `mpv`
penceresi kullanılır. Gömülü oynatıcı libmpv bulamazsa (ör. eksik sistem paketi) harici
oynatıcıya düşer. AppImage ve Flatpak libmpv'yi kendi içinde taşır; deb/rpm `mpv`
paketinin sağladığı libmpv'yi kullanır.

### Kaynaktan derleme

Gerekli sistem bağımlılıkları:

- **Debian/Ubuntu:** `sudo apt install libgtk-4-dev libadwaita-1-dev mpv libmpv-dev pkg-config build-essential cmake libclang-dev`
- **Fedora:** `sudo dnf install gtk4-devel libadwaita-devel mpv mpv-libs-devel pkgconf-pkg-config gcc-c++ make cmake clang-devel`
- **Arch:** `sudo pacman -S gtk4 libadwaita mpv pkgconf base-devel cmake clang`

Testleri çalıştırmak için ayrıca `ffmpeg`, `xvfb` ve `xauth` gerekir.

Güncel stable Rust kurulu olmalı:

```bash
git clone https://github.com/veilzon/animecix-linux.git
cd animecix-linux
cargo build --release
./target/release/animecix
```

Release derlemesi CI ile aynı şekilde `cargo build --release --locked` ile yapılır.

---

## Güncelleme

Uygulama AppImage, .deb, .rpm ve Flatpak kurulumlarında başlangıçta yeni sürümü denetler:

- **Otomatik:** *Ayarlar → Güncelleme → Otomatik Güncelleme* açıkken yeni sürüm bulunursa
  onay kutusu çıkar; “Güncelle ve Yeniden Başlat” deyince indirir, kurar ve uygulamayı yeniden başlatır.
- **Elle:** *Ayarlar → Şimdi Güncelle* ile istediğin an kontrol edebilirsin.
- **Paketler:** .deb/.rpm güncellemeleri GitHub'dan indirilip sistem paket
  yöneticisiyle (`apt-get`/`dnf`/`zypper`) kurulur; kurulum sonrası sürüm
  doğrulanır. Doğrudan dosyadan kurulumda `apt upgrade`/`dnf upgrade` bu dosyayı
  güncellemez; COPR gibi depo kurulumlarında paket yöneticisi kullanılabilir.
- **Flatpak:** Güncelleme `flatpak update` ile yürütülür; uygulama yeni sürümü
  başlangıçta bildirir.
- **Paralel indirme:** Güncelleme dosyaları birden çok bağlantıyla indirilir;
  sunucu desteklemezse tek bağlantıya düşülür.
Kaynaktan derlenen sürümde otomatik güncelleme devre dışıdır.

---

## Geliştiriciler için derleme & yayın

Sürüm hazırlığı:

1. `VERSION`, `Cargo.toml` (yalnız ilk üç parça), `CHANGELOG.md` ve uygulama içi
   `changelog_items` metnini güncelle; ardından
   `python3 packaging/update-metainfo.py --write` ile Flatpak/AppStream
   metainfo sürümünü eşitle. 1.5.0'dan sonraki sürümler dört parçalıdır
   (ör. `1.5.0.0009`); dördüncü parça 1–4 haneli sayısal bir değerdir (`0001`–`9999`).
2. Testleri çalıştır:

   ```bash
   xvfb-run -a cargo test --release --bin animecix -- --test-threads=1
   cargo test --release --test refcell_guard --test next_episode
   python3 tests/skip_harness.py
   python3 tests/flatpak_updater.py
   ```

3. Tag’i oluştur ve gönder:

   ```bash
   git tag -a vX.Y.Z -m "AnimeciX vX.Y.Z"
   git push origin main vX.Y.Z
   ```

   Tag adı `VERSION` dosyasındaki değerle birebir aynı olmalıdır; Cargo sürümü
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
   gh release edit vX.Y.Z --draft=false --latest
   ```

   `.github/workflows/package.yml` yayınlanan release’e deb/rpm paketlerini ekler.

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
| `ANIMECIX_SMOKE_THEME=bordo` | `--player-smoke` teması: `koyu`, `bordo`, `orman`, `lacivert`, `mor`, `aurora`, `gunbatimi`, `neon`. |
| `ANIMECIX_SMOKE_HWDEC=auto` | `--player-smoke` donanım decode modu: `off` (varsayılan) veya `auto`. |
| `ANIMECIX_FAKE_INSTALL_KIND=deb` | Yalnız debug derlemede güncelleme akışındaki kurulum türünü taklit eder (`deb`, `rpm`, `arch` veya `appimage`). |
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

---

## Klavye Kısayolları

| Kısayol | İşlev |
|---|---|
| `F1` | Kısayollar penceresini aç |
| `F11` | Tam ekran |
| `/` | Bölüm ekranında hızlı bölüm arama |
| `Ctrl+S` | Arama penceresini açar |
| `Space` | Oynatıcıda oynat / duraklat |
| `←` / `→` | Oynatıcıda 10 sn geri / ileri |
| `↑` / `↓` | Oynatıcıda sesi artır / azalt |
| `F` | Oynatıcıda tam ekran |
| `A` | Oynatıcıda ekranı doldur / orijinal oran |
| `s` / `e` | Oynatıcıda introyu / outroyu atla |
| `n` / `p` | Oynatıcıda sonraki / önceki bölüm |
| `m` | Oynatıcıda sesi aç / kapat |
| `Shift+M` | Gömülü oynatıcıda çalan şarkıyı tarayıcıda aç (harici mpv'de `M`) |
| `Ctrl+RIGHT` | Yalnızca harici mpv'de sonraki bölüm |
| `Esc` | Tam ekrandan / maximize'dan çık |

Bölüm hızlı araması ve ana arama kısayolu *Ayarlar* ekranından değiştirilebilir;
oynatıcı tuşları sabittir.

---

## Yapılandırma & Veri

Başlıca veriler şurada tutulur:

```
~/state.json                              # izleme geçmişi, favoriler, maraton, ilerleme
~/.local/share/animecix/settings.json     # ayarlar
~/.local/share/animecix/downloads.json    # indirme kuyruğu
~/.local/share/animecix/follow/           # yayın takibi listesi ve bildirim defteri
~/.local/share/animecix/backups/          # son 5 otomatik yedek
~/.local/share/animecix/restart.log       # güncelleme sonrası yeniden başlatma günlüğü
~/.cache/animecix/                        # API ve kapak önbelleği
~/.cache/animecix/updates/                # indirilen güncelleme paketleri
```

### Yedekleme ve geri yükleme

**Ayarlar → Veri Yönetimi → Verileri Dışa Aktar** ile ayarlar, izleme verileri
ve yayın takibi tek bir JSON dosyasına yedeklenir. Gizli alanlar
(`cf_clearance`, `official_skip_secret`) ve cihaza özel yollar yedeğe girmez.

**Verileri İçe Aktar** ile bir yedek seçilir; özetin ardından **Tam Geri Yükle**
veya **Birleştir** seçilebilir. Her iki modda önce mevcut durum otomatik
yedeklenir. **Önceki Yedekler** bölümü son 5 otomatik yedeği listeler ve tek
tıkla geri yüklemeyi sağlar; **Tüm Yedekleri Sil** ile otomatik yedekler
kaldırılabilir.

**Tüm Verileri Sıfırla** canlı verileri, indirme kuyruğunu ve önbelleği siler;
otomatik yedekleri korur ve sıfırlama öncesi ayrıca güvenlik yedeği alır.

**Uygulamayı Kaldır (Verileri Koru)** paketi/uygulamayı kaldırır; izleme
geçmişi, ayarlar, takip listesi ve yedekler korunur. Flatpak'ta kaldırma
komutu terminalde gösterilir.

---

## Performans

Uygulama, ağ gecikmesini azaltmak için aşağıdaki teknikleri kullanır:

- **HTTP/2 multiplexing**: Tek TCP/TLS bağlantısı üzerinden çoklu eşzamanlı akış; özellikle
  ana sayfadaki onlarca kapak görselini sıraya sokmadan paralel getirir.
- **Bağlantı havuzu & keep-alive**: Boşta bağlantılar 20 sn boyunca sıcak tutulur
  (`pool_idle_timeout`), böylece her istekte tekrar TLS el sıkışması yapılmaz.
- **Paralel kapak indirme**: 3 worker ile kapaklar eşzamanlı çekilir (diskte 7 gün önbellekli).
- **Kapak belleği**: LRU 16 MB / 128 doku; gizli sayfalarda doku referansları bırakılır.
- **API önbelleği**: Süresi dolmuş kayıt yenilenirken ağ hatası olursa son önbellek
  kullanılır; çevrimdışıyken eski veri gösterilebilir.

> Geliştiriciler: `ANIMECIX_BENCH=1 ./target/release/animecix` ile her isteğin süresini
> stderr'a loglayabilir (davranışı etkilemez).

---

## Resmi İntro/Outro Verisi

AnimeciX, intro ve outro süreleri ile açılış/kapanış şarkı bilgilerini
AnimeciX'in resmi video altyapısından alır; sonuç 6 saat önbelleğe alınır.
Gömülü oynatıcıda plan video başladıktan sonra arka planda çözülür; harici mpv
yolunda video açılmadan önce çözülür.

**Davranış**:
- `s` / `e` tuşları intro/outro sonuna atlar; indirilmiş bölümlerde de çalışır.
  Gömülü oynatıcıda uygulama bildirimi, harici mpv'de OSD gösterilir.
- Gömülü oynatıcıda şarkı kartı intro/outro penceresinde sol altta görünür ve
  10 sn sonra gizlenir; `Shift+M` şarkıyı tarayıcıda açar. Harici mpv'de şarkı
  bilgisi yine intro/outro aralığında gösterilir.
- Gömülü oynatıcıda atla düğmesi ve şarkı kartı, harici mpv'de intro/outro
  bildirimleri ve `Shift+M` ipucu Ayarlar'dan kapatılabilir; tuşlar çalışmaya
  devam eder.

---

## Lisans

[MIT](LICENSE) © 2026 veilzon
