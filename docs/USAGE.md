# Kullanım ve Özellikler

[← README](../README.md)

## Özellikler

- **Oynatma**: Uygulama içinde açılan oynatıcı; otomatik tam ekran, intro/outro atlama, çalan şarkı bilgisi, sonraki/önceki bölüm ve kaynak seçimi. İstersen harici oynatıcı da kullanabilirsin.
- **Kaynak ve kalite**: Bölümü açmadan veya indirmeden önce fansub seçebilirsin. Oynatıcıda kaynak ve kalite değiştirilebilir; bir kaynak açılmazsa sıradaki kaynak otomatik denenir.
- **İndirme**: Bölüm veya film indirme, duraklatma ve devam ettirme, toplu indirme. İndirilen bölümler çevrimdışı açılır; açarken yerel dosya mı internet mi kullanılacağı sorulur.
- **Keşif**: Ana sayfada öne çıkanlar ve devam rafı, tür ve sıralamaya göre keşfetme, takvim, haberler ve arama.
- **Mobil takvim**: Android'de ayrı Takvim sekmesi; günlere göre yayınlanan bölümler, arama, yayın saati ve "Sadece kitaplığım" filtresi.
- **Klipler**: Topluluğun paylaştığı dikey klipler ana sayfada listelenir; spoiler içerenler bulanık görünür.
- **Takip**: Favoriler, sıralanabilir izleme maratonu, geçmiş, kaldığın yerden devam ve izleme istatistikleri.
- **Birlikte İzle**: En fazla 4 kişiyle aynı bölümü senkron izleme; oda sohbeti ve bas-konuş ses.
- **Yayın takibi**: Takip ettiğin yapımlara yeni bölüm gelince uygulama içinde veya masaüstü bildirimiyle haber.
- **Komut asistanı (masaüstü)**: `Ctrl+K` ile doğal dille bölüm açma, arama, indirme, oynatıcı ve ayar komutları.
- **Discord**: Discord'da ne izlediğin görünür; aktif odada profil kartından odana katılma bağlantısı paylaşılır.
- **Görünüm**: 10 koyu tema, animasyonlu arka planlar, arayüz ölçeği ve yumuşak kaydırma.
- **Ayarlar**: Tema, kısayollar, indirme klasörü, masaüstü bildirimleri, veri yedekleme ve geri yükleme.
- **Güncelleme**: Uygulama yeni sürümü kendisi kontrol eder ve tek tıkla güncelleyebilir.
- **Yerel kullanım**: Favoriler, geçmiş ve izleme ilerlemesi cihazında saklanır; hesap açmak gerekmez.

## Komut Asistanı (Masaüstü)

`Ctrl+K` (veya sağ üstteki **Komut**) komut panelini açar. Sohbet edebilir, soru sorabilir veya doğal dille uygulama komutları verebilirsin.

- **Kurulum:** Ayarlar → AI Asistanı bölümünde OpenCode Go anahtarını girip **Test et** ile bağlantıyı doğrula. Anahtar cihazda saklanır.
- **Örnek komutlar:**
  - `anime öner`, `kısa komedi bir şey öner`, `karanlık fantastik ne izlesem?`
  - `bugün ne yayınlanıyor?`, `sadece kitaplığımdan yarın ne var?`
  - `kaldığım yerden devam et`, `favorilerimde ne var?`, `indirmeler ne durumda?`
  - `K-On!! 2. sezon 10. bölümü aç`
  - `sonraki bölüm`, `30 sn geri sar`, `sesi %40 yap`, `1.5x yap`
  - `1080p'ye geç`, `VeilzonSubs'a geç`
  - `2024 bilim kurgu animeleri`
  - `bunu 1080p indir`, `indirmeleri duraklat`
  - `indirme bağlantısı 8 olsun`
  - `bu şarkı ne?`, `tema neon olsun`, `keşfet'i aç`
  - `bunu maratona ekle`, `geçmişten sil`, `izlendi işaretle`, `izlendi işaretini kaldır`
  - `şu bölümün indirmesini duraklat`, `şu bölümün indirmesini devam ettir`
  - `ekran görüntüsü al`
  - `bunu tarayıcıda aç`, `bağlantıyı kopyala`, `indirme klasörünü aç`, `indirilen dosyanın klasörünü göster`
- **Kitaplık, indirme ve dış bağlantılar:** Maratona ekleme/çıkarma, geçmişten silme ve izlendi işaretleme dışında tek bir bölümün indirmesini duraklatıp devam ettirebilirsin. Oynatıcının o anki karesini ekran görüntüsü olarak `Pictures/AnimeciX` altına kaydedip panoya kopyalar; açık seriyi/bölümü tarayıcıda açar, bağlantıyı panoya kopyalar ve indirme klasörünü dosya yöneticisinde gösterir.
- **Öneri ve sohbet:** “Anime öner” dediğinde asistan doğrudan sayfa açmaz; favorilerin, geçmişin ve maratonuna göre katalogdan gerçek adaylar seçer, kısa gerekçelerle metin olarak sunar. Öneri kartlarındaki **Bölümleri aç** ve **Favorilere ekle** düğmelerini kullanabilirsin.
- **Canlı işlemler:** Asistan bir işlem yaparken hangi adımda olduğunu canlı satırda gösterir; metin nazikçe parlar. Birden fazla adım gereken işlerde önce kısa bir plan cümlesi yazar, sonra adımları katlanabilir bir “Toplam N işlem” grubunda toplar. Tek adımlı komutlarda ekstra anlatım yapmaz.
- **Çok adımlı işler:** “Bunu favorilere ekle ve bugün yayını var mı söyle” gibi istekleri birden fazla araçla tamamlar. Gerekirse katalog, takvim, kitaplık veya yardım araçlarını kullanır; gerekirse yakın bir sayfayı açar.
- **Ayarlar:** Ayarlar ekranındaki güvenli seçeneklerin tamamını sorabilir ve değiştirebilirsin: `tema neon olsun`, `arayüz ölçeğini %110 yap`, `indirmeleri 4 bağlantıya çıkar`, `haber yazısını büyüt`, `arka plan takibini aç`, `Discord RPC'yi kapat` gibi. API anahtarı, çerez ve resmi imza sırrı gibi hassas değerler asistan tarafından okunmaz veya değiştirilmez.
- **Kendi yeteneklerin:** Çok adımlı bir rutini “bunu yetenek olarak kaydet” diyerek veya asistanın sonunda önerdiği kaydetme isteğini onaylayarak saklayabilirsin. Örneğin “Akşam rutini” = indirmeleri duraklat + kısa komedi öner + bugünkü takvimi göster. Sonra `yeteneklerimi göster`, `akşam rutinini çalıştır`, `akşam rutinini sil` diyebilirsin. Kayıtlı yetenekler `~/.local/share/animecix/assistant_skills.json` dosyasında tutulur; silme, toplu indirme ve ayar adımları yine onay ister.
- **Onay:** Silme, izlendi işaretini kaldırma, toplu indirme ve ayar değişiklikleri önce onay ister. Belirsiz başlıklarda kısa seçenekler sunar.
- **Kontroller:** İş sürerken panel odak kaybında kapanmaz; **Durdur** veya `Esc` ile durdurabilirsin. Boştayken `Esc`, dışarı tıklama veya sağ üstteki `×` paneli kapatır; `↑`/`↓` yazılan komutları gezinir.
- **Not:** OpenCode Go hesabı ve anahtarı gerekir; kullanım OpenCode Go kotasından düşer.

## Mobil Takvim

Android'de alt menüdeki **Takvim** sekmesi yayın takvimini açar. Ana sayfadaki Takvim kartı da bu sekmeye gider.

- Üstteki gün şeridinden gün seç; bugün ve yaklaşan günler öne çıkar.
- "Takvimde ara…" kutusuyla seri, bölüm adı veya `S01E07` biçiminde arayabilirsin.
- "Sadece kitaplığım" filtresi favori ve maratonundaki yapımları gösterir.
- Bir bölüme dokununca detay sayfası açılır; "Yenile" takvimi yeniden yükler.
- Geniş ekranda yan paneldeki Takvim kartındaki "Tümü" de bu sekmeye götürür.

## Yayın Takibi

Takvim sayfasındaki arama kutusundan yapımı bul ve satırdaki zil düğmesine basarak takibe al. Takip ettiğin yapımlarda düğme onay işaretine döner.

- Yeni bölüm çıktığında uygulama açıkken bildirim görürsün.
- **Bölümleri Yenile** düğmesiyle listeyi hemen kontrol edebilirsin; açık olan bölüm sayfası da yeni bölümde kendini yeniler.
- **Ayarlar → Yayın Takibi → Uygulama Kapalıyken Bildir** açıksa yeni bölümler için masaüstü bildirimi alırsın.
- Aynı bölüm için tekrar bildirim gelmez; ilk takipte eski bölümler toplu bildirilmez.
- Takipten çıkarınca bekleyen bildirimler iptal olur. Flatpak'ta uygulama kapalıyken bildirim kapalıdır; uygulama açıkken çalışır.

## Birlikte İzle

Oynatıcıdaki **Birlikte İzle** düğmesiyle en fazla 4 kişilik oda kurulur. Oda kodun 10 dakika geçerlidir; kodu yalnızca davet ettiğin kişilere gönder. Katılmak için hesap gerekmez.

- **Oynatmayı sen yönetirsin**: Oynat, duraklat, ileri/geri sar ve bölüm değiştir komutlarını odayı kuran kişi yönetir. Diğerleri otomatik olarak aynı yere gelir.
- **Bağlantı**: Aynı ağda veya farklı ağlardan biri diğerine bağlanabilir; video yayını ağdan geçmez, yalnızca oynatma senkronu, sohbet ve ses paylaşılır.
- **Sohbet**: Oynatıcının üst barındaki **Sohbet** düğmesiyle açılır.
- **Ses**: `V` tuşunu basılı tutarak konuşabilirsin; yankı engelleme yoktur, kulaklık önerilir.

## Ekran Görüntüleri

_ekran görüntüleri her zaman güncel olmayabilir._

<div align="center">

| | |
|:---:|:---:|
| <img src="../screenshots/anasayfa.png" width="100%" alt="Ana Sayfa"> | <img src="../screenshots/bölümler.png" width="100%" alt="Bölümler"> |
| **Ana Sayfa** | **Bölümler** |
| <img src="../screenshots/keşfet.png" width="100%" alt="Keşfet"> | <img src="../screenshots/film.png" width="100%" alt="Film"> |
| **Keşfet** | **Film** |
| <img src="../screenshots/favoriler.png" width="100%" alt="Favoriler"> | <img src="../screenshots/maraton.png" width="100%" alt="İzleme Maratonu"> |
| **Favoriler** | **İzleme Maratonu** |
| <img src="../screenshots/geçmiş.png" width="100%" alt="Geçmiş"> | <img src="../screenshots/istatistikler.png" width="100%" alt="İstatistikler"> |
| **Geçmiş** | **İstatistikler** |
| <img src="../screenshots/takvim.png" width="100%" alt="Yayın Takvimi"> | <img src="../screenshots/haberler.png" width="100%" alt="Haberler"> |
| **Yayın Takvimi** | **Haberler** |
| <img src="../screenshots/indirilenler.png" width="100%" alt="İndirilenler"> | <img src="../screenshots/ayarlar.png" width="100%" alt="Ayarlar"> |
| **İndirilenler** | **Ayarlar** |
| <img src="../screenshots/kısayollar.png" width="100%" alt="Kısayollar"> | |
| **Kısayollar (F1)** | |

</div>

## Performans

- Kapaklar hızlı yüklenir; sayfalar ve bölümler çabuk açılır.
- Görseller cihazda saklanır; aynı sayfaya döndüğünde tekrar indirilmez.
- Ağ kesintisinde son görünen bilgiler gösterilebilir.

## İntro/Outro Atlama ve Şarkı Bilgisi

AnimeciX, intro/outro sürelerini ve açılış/kapanış şarkı bilgilerini AnimeciX'in resmi video altyapısından alır.

- `s` / `e` tuşları intro/outro sonuna atlar; indirilmiş bölümlerde de çalışır.
- Uygulama içi oynatıcıda şarkı kartı intro/outro sırasında sol altta görünür ve 10 saniye sonra gizlenir; `Shift+M` şarkıyı tarayıcıda açar.
- Atla düğmesi, şarkı kartı ve bildirimler Ayarlar'dan kapatılabilir; tuşlar çalışmaya devam eder.
