# Kurulum

[← README](../README.md)

## Android

1. [Releases](https://github.com/veilzon/animecix-linux/releases/latest) sayfasından ya da doğrudan [AnimeciX-1.5.0.0027-mobile.apk](https://github.com/veilzon/animecix-linux/releases/download/v1.5.0.0027/AnimeciX-1.5.0.0027-mobile.apk) dosyasını indir.
2. Dosyayı telefonda açıp kurulumu onayla. Telefon "bilinmeyen kaynak" izni isterse bu izni ver.
3. Play Protect tarama isterse "Tara"ya dokun; uyarı çıkarsa "Daha fazla ayrıntı → Yine de yükle" ile devam et.

Android 8.0 ve üzeri, arm64 telefonlar içindir. Favoriler, geçmiş ve maraton telefon ile bilgisayar arasında eşitlenir.

> Daha önceki deneme sürümünü kurduysan, yeni sürümü kurmadan önce eski uygulamayı kaldırman gerekir; eşitlenmiş favoriler, geçmiş ve maraton yeniden kurunca geri gelir.

## Flatpak (önerilen)

Flatpak kuruluysa tek komutla kur:

```bash
flatpak install --from https://veilzon.github.io/animecix-flatpak/animecix.flatpakref
```

Flatpak uygulamayı kendi depomuzdan kurar; gerekli temel bileşenler Flathub'dan otomatik gelir. Uygulama açılışta güncellemeyi denetler; manuel güncelleme:

```bash
flatpak update io.github.veilzon.AnimeciX
```

Kaldırma:

```bash
flatpak uninstall io.github.veilzon.AnimeciX
```

## AppImage

1. [Releases](https://github.com/veilzon/animecix-linux/releases) sayfasından `AnimeciX-x86_64.AppImage` dosyasını indirin.
2. Çalıştırılabilir yapın ve açın:

   ```bash
   chmod +x AnimeciX-x86_64.AppImage
   ./AnimeciX-x86_64.AppImage
   ```

AppImage tek dosyadır; güncel bir masaüstü Linux dağıtımında ek kurulum gerektirmez. Oynatıcı ve indirme bileşenleri paketin içindedir. Farklı bir oynatıcı kullanmak istersen sistemde kurulu olmalıdır.
İstersen masaüstü başlatıcısını **Ayarlar → Masaüstü Başlatıcısını Sistemime Kur** ile ekleyebilirsin.

## Debian / Ubuntu (.deb)

[Releases](https://github.com/veilzon/animecix-linux/releases/latest) sayfasından
`animecix_*_amd64.deb` dosyasını indir ve kur:

```bash
sudo apt install ./animecix_*_amd64.deb
```

Debian 12+ ve Ubuntu 24.04+ içindir. Gerekli bileşenler kurulum sırasında otomatik yüklenir. Güncellemeler uygulama içinden yapılır;
doğrudan `.deb` dosyasıyla kurulumda `sudo apt upgrade` bu dosyayı güncellemez.

## Fedora / RPM

### COPR (önerilen)

```bash
sudo dnf copr enable veilzon/animecix
sudo dnf install animecix
```

COPR deposu güncel Fedora sürümleri için hazırlanır. Güncelleme:

```bash
sudo dnf upgrade animecix
```

> Fedora'da video oynatma bileşeni sistemde yoksa önce RPM Fusion deposunu eklemen gerekir:
> ```bash
> sudo dnf install https://download1.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm
> ```

### Doğrudan RPM

[Releases](https://github.com/veilzon/animecix-linux/releases/latest) sayfasından
`animecix-*.x86_64.rpm` dosyasını indir ve kur:

```bash
sudo dnf install ./animecix-*.x86_64.rpm
```

Fedora 40+ içindir. Gerekli bileşenler kurulum sırasında otomatik yüklenir. Güncellemeler uygulama içinden yapılır; doğrudan `.rpm` dosyasıyla kurulumda
`sudo dnf upgrade` bu dosyayı güncellemez. COPR kurulumunda `sudo dnf upgrade animecix`
kullanılabilir.

## Arch Linux

Kendi imzalı depomuzdan (AUR gerekmez) tek komutla kurulum:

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

Güncelleme: Uygulama içi denetim bu depoyu kullanır; terminalden
`sudo pacman -Syu` da kullanılabilir. Gerekli bileşenler kurulum sırasında otomatik yüklenir.

## Gentoo

Kendi paket depomuzdan kaynaktan derlenir:

```bash
sudo eselect repository add animecix git https://github.com/veilzon/animecix-gentoo.git
sudo emaint sync -r animecix
sudo mkdir -p /etc/portage/package.accept_keywords
echo 'media-video/animecix ~amd64' | sudo tee /etc/portage/package.accept_keywords/animecix
sudo emerge -av media-video/animecix
```

Bu sürüm `~amd64` olarak işaretlidir; gerekli bileşenler kurulum sırasında otomatik yüklenir.

## Sistem gereksinimleri

- **Ortak:** x86_64 Linux (Wayland veya X11) ve internet bağlantısı.
- **Flatpak:** Flatpak kurulu olmalı.
- **AppImage:** Güncel bir masaüstü Linux dağıtımı (çok eski sürümlerde çalışmayabilir). FUSE yoksa `./AnimeciX-x86_64.AppImage --appimage-extract-and-run` kullan.
- **.deb:** Debian 12+ / Ubuntu 24.04+.
- **.rpm:** Fedora 40+.
- **Arch:** güncel Arch Linux.
- **Gentoo:** `~amd64`.
- **Android:** Android 8.0 ve üzeri, arm64 telefon.

> Tüm sürümler ve eski paketler: [Releases](https://github.com/veilzon/animecix-linux/releases).

## Oynatıcı

Varsayılan olarak video **uygulama içinde** açılır; ayrı bir oynatıcı penceresi oluşmaz. **Ayarlar → Gömülü Oynatıcı** kapatılırsa harici oynatıcı
penceresi kullanılır. Uygulama içi oynatıcı başlatılamazsa otomatik olarak harici
oynatıcıya geçilir. Flatpak ve AppImage oynatıcı bileşenini kendi içinde getirir; .deb ve .rpm sistemdeki oynatıcı bileşenini kullanır.

## Güncelleme

Uygulama AppImage, .deb, .rpm, Arch ve Flatpak kurulumlarında başlangıçta yeni sürümü denetler:

- **Otomatik:** *Ayarlar → Güncelleme → Otomatik Güncelleme* açıkken yeni sürüm bulunursa
  onay kutusu çıkar; “Güncelle ve Yeniden Başlat” deyince indirir, kurar ve uygulamayı yeniden başlatır.
- **Elle:** *Ayarlar → Şimdi Güncelle* ile istediğin an kontrol edebilirsin.
- **Paketler:** .deb/.rpm güncellemeleri GitHub'dan indirilip sistem paket
  yöneticisiyle kurulur; kurulum sonrası sürüm
  doğrulanır. Doğrudan dosyadan kurulumda `apt upgrade`/`dnf upgrade` bu dosyayı
  güncellemez; COPR gibi depo kurulumlarında paket yöneticisi kullanılabilir.
- **Flatpak:** Güncelleme `flatpak update` ile yürütülür; uygulama yeni sürümü
  başlangıçta bildirir.
- **Paralel indirme:** Güncelleme dosyaları birden çok bağlantıyla indirilir;
  sunucu desteklemezse tek bağlantıya düşülür.
- **Android:** Yeni sürümü Releases sayfasından indirip kurarak güncellersin.
Kaynaktan derlenen sürümde otomatik güncelleme kapalıdır.

## Kaynaktan derleme

Gerekli geliştirici bileşenleri ve derleme adımları için [Geliştirme ve Yayın](DEVELOPMENT.md#kaynaktan-derleme) dokümanına bakın.
