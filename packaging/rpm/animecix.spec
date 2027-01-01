Name:           animecix
Version:        1.5.0.0027
Release:        1%{?dist}
Summary:        Türkçe anime, dizi ve film izleme istemcisi
License:        MIT
URL:            https://github.com/veilzon/animecix-linux
Source0:        https://github.com/veilzon/animecix-linux/archive/refs/tags/v%{version}.tar.gz
# yggstack prebuilt binary has no ELF build-id; skip debuginfo generation.
%global debug_package %{nil}

BuildRequires:  cargo
BuildRequires:  curl
BuildRequires:  rust
BuildRequires:  gtk4-devel
BuildRequires:  libadwaita-devel
BuildRequires:  alsa-lib-devel
BuildRequires:  pkgconf-pkg-config
BuildRequires:  cmake
BuildRequires:  gcc-c++
BuildRequires:  make
BuildRequires:  clang-devel
BuildRequires:  perl
BuildRequires:  nasm
BuildRequires:  zlib-devel
BuildRequires:  git

Requires:       mpv
Requires:       mpv-libs
Requires:       alsa-lib
Requires:       libglvnd-gles
Requires:       gtk4
Requires:       libadwaita
Requires:       aria2

%description
AnimeciX; GTK4/libadwaita ile yazılmış, gömülü libmpv tabanlı Türkçe anime,
dizi ve film izleme istemcisidir. İndirme yöneticisi, Discord Rich
Presence, intro/outro atlama ve çevrimdışı oynatma içerir.

%prep
%autosetup -n animecix-linux-%{version}
%ifarch aarch64
curl -fsSL --retry 3 -o yggstack-linux-arm64 \
  https://github.com/DrewCyber/yggstack-ng/releases/download/v0.0.5/yggstack-linux-arm64
%else
curl -fsSL --retry 3 -o yggstack-linux-amd64 \
  https://github.com/DrewCyber/yggstack-ng/releases/download/v0.0.5/yggstack-linux-amd64
%endif

%build
# Test/dağıtım paketinde RPM'in varsayılan debuginfo bayraklarını kullanma;
# Cargo profili (LTO + strip) yeterli ve derleme süresini kısaltır.
RUSTFLAGS="" cargo build --release --locked

%install
install -Dm644 LICENSE %{buildroot}%{_datadir}/licenses/%{name}/LICENSE
install -Dm755 target/release/animecix %{buildroot}%{_bindir}/animecix
install -Dm755 target/release/animecix-calendar %{buildroot}%{_bindir}/animecix-calendar
%ifarch aarch64
install -Dm755 yggstack-linux-arm64 %{buildroot}%{_bindir}/yggstack
%else
install -Dm755 yggstack-linux-amd64 %{buildroot}%{_bindir}/yggstack
%endif

mkdir -p %{buildroot}%{_datadir}/animecix/assets
cp -r assets/* %{buildroot}%{_datadir}/animecix/assets/
install -Dm755 packaging/post-install-cleanup.sh \
    %{buildroot}%{_datadir}/animecix/post-install-cleanup.sh
install -Dm755 packaging/post-remove-cleanup.sh \
    %{buildroot}%{_datadir}/animecix/post-remove-cleanup.sh
if [ -f assets/ATTRIBUTION-yggstack.md ]; then
    install -Dm644 assets/ATTRIBUTION-yggstack.md \
        %{buildroot}%{_datadir}/animecix/ATTRIBUTION-yggstack.md
else
    mkdir -p %{buildroot}%{_datadir}/animecix
    cat > %{buildroot}%{_datadir}/animecix/ATTRIBUTION-yggstack.md <<'EOF'
# yggstack (yggstack-ng)

- Proje: https://github.com/DrewCyber/yggstack-ng
- Sürüm: v0.0.5
- Kaynak kodu: https://github.com/DrewCyber/yggstack-ng/tree/v0.0.5
- Lisans: MPL-2.0 - https://mozilla.org/MPL/2.0/
EOF
fi

mkdir -p %{buildroot}%{_datadir}/applications
cat > %{buildroot}%{_datadir}/applications/tr.com.animecix.desktop <<'EOF'
[Desktop Entry]
Type=Application
Name=AnimeciX
GenericName=Anime İzleme Uygulaması
Comment=Anime, dizi ve film izleme istemcisi
Exec=animecix %u
Icon=tr.com.animecix
Terminal=false
Categories=AudioVideo;Video;
MimeType=x-scheme-handler/discord-1568654241290125382;
StartupWMClass=tr.com.animecix
Keywords=anime;video;player;izle;
EOF

for s in 64 128 256 512; do
    install -Dm644 "assets/icon-${s}.png" \
        "%{buildroot}%{_datadir}/icons/hicolor/${s}x${s}/apps/tr.com.animecix.png"
done

%post
update-desktop-database %{_datadir}/applications >/dev/null 2>&1 || :
sh %{_datadir}/animecix/post-install-cleanup.sh || :

%preun
if [ "$1" = "0" ]; then
  sh %{_datadir}/animecix/post-remove-cleanup.sh || :
fi

%files
%{_datadir}/licenses/%{name}/LICENSE
%{_bindir}/animecix
%{_bindir}/animecix-calendar
%{_bindir}/yggstack
%{_datadir}/applications/tr.com.animecix.desktop
%{_datadir}/icons/hicolor/*/apps/tr.com.animecix.png
%{_datadir}/animecix

%changelog
* Tue Dec 29 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0026-1
- AnimeciX 1.5.0.0026 paketi
- Android cok baglantili indirme, intro/outro atlama ve sarki karti
- Canli ilerleme cubugu ve telefondan Discord paylasimi

* Sun Dec 27 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0025-1
- AnimeciX 1.5.0.0025 paketi
- Android uygulamasi ve QR ile telefon esitleme
- QR esitleme ve bolum kapaklari

* Sun Dec 27 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0022-1
- AnimeciX 1.5.0.0022 paketi
- Gecmis silme esitlemesi, favori kaldirma ve bolum kapaklari duzeltmeleri

* Sun Dec 27 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0021-1
- AnimeciX 1.5.0.0021 paketi
- Guvenli esitleme: veri silme korumasi, izlendi isaretleri ve maraton aktarimi

* Sun Dec 27 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0020-1
- AnimeciX 1.5.0.0020 paketi
- Telefonla esitleme sirasinda maraton silme ve zaman damgasi duzeltmeleri

* Sun Dec 27 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0019-1
- AnimeciX 1.5.0.0019 paketi
- Telefonla QR eslestirme ve arka planda veri esitleme
- VeilzonSubs yeni bolumlerin otomatik katalogdan acilmasi

* Sun Dec 20 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0016-1
- AnimeciX 1.5.0.0016 paketi
- Kapak yukleme ve onbellek duzeltmeleri
- Ondalik bolum numarali klipler ve Klipler rafi

* Sun Dec 20 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0015-1
- AnimeciX 1.5.0.0015 paketi
- Animasyonlu temalar, yumusak kaydirma ve sidebar secim animasyonu
- Sora yazi tipi
- Hero cipleri ve Son 8 hafta grafik hizalamasi
- Kalan sure gostergesi, ikon kontrast duzeltmesi ve otomatik ceviri

* Sun Dec 13 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0009-1
- AnimeciX 1.5.0.0009 COPR paketi
- Modern arayuz: yuzer yan meni rayi, sinematik hero, poster cerceveleri
- Cam oynatici kontrolleri ve seekbar chapter isaretleri

* Sun Dec 13 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0008-1
- AnimeciX 1.5.0.0008 COPR paketi
- VeilzonSubs VVC oynatma ayari (gomulu oynaticida, yoksa HEVC)

* Sat Dec 13 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0007-1
- AnimeciX 1.5.0.0007 COPR paketi
- VeilzonSubs otomatik warm ve gomulu client token
- Erken EOF retry ve tanilama logu

* Sat Dec 12 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0.0006-1
- AnimeciX 1.5.0.0006 COPR paketi
- VeilzonSubs klasorlu bucket yolu (K-On!/S2-xx.mkv)
- VeilzonSubs yeni workers.dev adresi
- MKV chapter tabanli intro/outro atlama ve offline skip
- Indirilenler cekmecesi durumu ve toplu silme

* Sat Dec 12 2026 veilzon <veilzon@users.noreply.github.com> - 1.5.0-1
- AnimeciX 1.5.0 COPR paketi
- Kaynak sabri ayari ve gec acilan kaynak/spinner duzeltmeleri
- 1080p indirme kalitesi ve VeilzonSubs indirme destegi
- Kaynak secicide Yeni rozeti

* Sat Dec 12 2026 veilzon <veilzon@users.noreply.github.com> - 1.4.9-1
- AnimeciX 1.4.9 COPR paketi
- VeilzonSubs K-On kaynak secenegi
- Klipler rafi tasma, bosluk ve fare ile kaydirma duzeltmeleri

* Sat Dec 12 2026 veilzon <veilzon@users.noreply.github.com> - 1.4.8-1
- AnimeciX 1.4.8 COPR paketi
- Klipler rafi ve uygulama ici klip oynatici
- Discord Birlikte Izle join presence duzeltmesi
- Birlikte Izle kapatma ve test tasima saglamlastirmasi

* Fri Dec 11 2026 veilzon <veilzon@users.noreply.github.com> - 1.4.7-1
- AnimeciX 1.4.7 COPR paketi
- Birlikte Izle misafir oynatma, ses ve host kapatma duzeltmeleri
- Bolum listesi 15 dk onbellek, yenile dugmesi ve otomatik tazeleme
- AppImage minimal libmpv ALSA ve ek ses decoderlari
- Arch paket cakismasi icin aciklayici guncelleme hatasi

* Sat Dec 05 2026 veilzon <veilzon@users.noreply.github.com> - 1.4.6-1
- AnimeciX 1.4.6 COPR paketi
- Birlikte Izle, HTTP sikistirma ve hizli bolum listeleri
- Yggdrasil yardimcisi prep asamasinda indirilir

* Tue Nov 17 2026 veilzon <veilzon@users.noreply.github.com> - 1.4.0-1
- AnimeciX 1.4.0 COPR paketi
- Gomulu libmpv oynatici varsayilan; harici mpv secenegi
- Fansub/kaynak secimi, Mega.nz destegi ve otomatik yedek kaynak
- Intro/outro atlama, otomatik outro atlama ve bolum cekmecesi
- Onbellek gostergesi, yukleme dongenci ve seek geri bildirimi
- Minimal AppImage, cok sezonlu bolum adlari ve tanitim videolari

* Sun Nov 15 2026 veilzon <veilzon@users.noreply.github.com> - 1.3.5-1
- AnimeciX 1.3.5 COPR paketi
- Flatpak ytdl-format oynatma düzeltmesi
