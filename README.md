# AnimeciX Linux

[![Web](https://img.shields.io/badge/Web-veilzon.github.io%2Fanimecix--linux-0969da?style=flat-square)](https://veilzon.github.io/animecix-linux/)
[![Releases](https://img.shields.io/github/v/release/veilzon/animecix-linux?style=flat-square)](https://github.com/veilzon/animecix-linux/releases/latest)
[![Android APK](https://img.shields.io/badge/Android-APK%20indir-3ddc84?style=flat-square&logo=android&logoColor=white)](https://github.com/veilzon/animecix-linux/releases/download/v1.5.0.0027/AnimeciX-1.5.0.0027-mobile.apk)
[![License: MIT](https://img.shields.io/github/license/veilzon/animecix-linux?style=flat-square)](LICENSE)

<img src="assets/hicolor/256x256/apps/tr.com.animecix.png" align="right" width="96" height="96" alt="AnimeciX">

**Linux ve Android için anime, dizi ve film izleme istemcisi.** Masaüstünde Flatpak (önerilen), AppImage, .deb/.rpm, Arch ve Gentoo paketleriyle; telefonda Android APK ile dağıtılır. Oynatıcı, çevrimdışı indirme, yayın takibi ve masaüstü komut asistanı içerir.

Sürüm notları için [CHANGELOG.md](CHANGELOG.md).

> ⚠️ Bu uygulama **gayriresmî** ve eğitim/kişisel kullanım amaçlıdır; herkese açık bir API
> kullanır. Hizmet sağlayıcıya zarar vermeden, kendi sorumluluğunuzda kullanın.

## Hızlı kurulum

**Android:** [AnimeciX-1.5.0.0027-mobile.apk](https://github.com/veilzon/animecix-linux/releases/download/v1.5.0.0027/AnimeciX-1.5.0.0027-mobile.apk) dosyasını indirip telefona kur.

**Masaüstü (önerilen) — Flatpak:**

```bash
flatpak install --from https://veilzon.github.io/animecix-flatpak/animecix.flatpakref
```

AppImage, .deb/.rpm, Arch, Gentoo, Android ve sistem gereksinimleri: [Kurulum](docs/INSTALL.md).

## Öne çıkanlar

- **Uygulama içi oynatıcı**: otomatik tam ekran, intro/outro atlama, şarkı kartı, kaynak ve kalite seçimi; harici oynatıcı isteğe bağlı.
- **İndirme yöneticisi**: bölüm ve film indirme, kaldığı yerden devam, toplu indirme, çevrimdışı oynatma.
- **Birlikte İzle**: en fazla 4 kişilik senkron oda; farklı ağlardan bağlantı, oda sohbeti ve bas-konuş ses.
- **Takip ve keşif**: mobil ve masaüstünde yayın takvimi, yeni bölüm bildirimleri, favoriler, maraton, geçmiş, istatistikler, klipler.
- **Komut asistanı (masaüstü)**: `Ctrl+K` ile sohbet, gerekçeli anime önerileri, kitaplık işlemleri (maratona ekleme, geçmişten silme, izlendi işaretleme), tek bölüm indirmesini duraklatma/devam ettirme, ekran görüntüsü alma, tarayıcıda açma, bağlantıyı panoya kopyalama ve klasörü gösterme, tüm güvenli ayarlar ve kendi kaydettiğin özel yetenekler; canlı işlem adımları, parlayan durum satırı ve Durdur düğmesi.
- **Kişiselleştirme**: 10 koyu tema (animasyonlu arka planlar dahil), gömülü Sora yazı tipi, arayüz ölçeği ve klavye kısayolları.

## Dokümantasyon

| Doküman | İçerik |
|---|---|
| [Kurulum](docs/INSTALL.md) | Android APK, Flatpak, AppImage, .deb, RPM/COPR, Arch, Gentoo, sistem gereksinimleri, güncelleme |
| [Kullanım ve Özellikler](docs/USAGE.md) | Ayrıntılı özellikler, Yayın Takibi, Birlikte İzle, komut asistanı, ekran görüntüleri, intro/outro |
| [Geliştirme ve Yayın](docs/DEVELOPMENT.md) | Kaynaktan derleme, sürüm/yayın adımları, ortam değişkenleri, tanı komutları |
| [Başvuru](docs/REFERENCE.md) | Klavye kısayolları, veri yolları, yedekleme ve geri yükleme |

## Lisans

[MIT](LICENSE) © 2026 veilzon
