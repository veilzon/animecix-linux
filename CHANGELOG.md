# Changelog — v1.5.0.0009 (güncel sürüm notları)

- **Modern arayüz:** Yüzen yan menü rayı, sinematik hero (meta çipleri +
  büyük başlık), poster çerçeveleri ve gölgeler, devam kartlarında hap
  ilerleme çubuğu. Headerbar zeminle birleşti; pencere butonları yüzer hap.
- **Oynatıcı:** Cam alt kontrol çubuğu; seekbar üzerinde OP/ED chapter
  çentikleri.
- **Erişilebilirlik:** Azaltılmış harekete saygı, görünür odak halkaları,
  tema kontrast koruması.

# Changelog — v1.5.0.0008 (güncel sürüm notları)

- **VeilzonSubs VVC oynatma ayarı:** Ayarlar'a "VeilzonSubs bölümlerini VVC
  desteğiyle oynat" eklendi (varsayılan kapalı). Açıkken ve gömülü oynatıcı
  kullanılırken bölümler `K-On-VVC/` yolundan açılır; dosya henüz yoksa
  sessizce HEVC yoluna düşülür. Harici oynatıcıda HEVC kullanılır.

# Changelog — v1.5.0.0007 (güncel sürüm notları)

- **VeilzonSubs otomatik warm:** K-On! bölümü oynatılırken istemci worker'a
  fire-and-forget `/warm` isteği gönderir; worker dosyayı 16 MB'lık parçalar
  halinde R2 hot cache'e alır. Sonraki oynatma/seek R2 üzerinden hızlanır;
  warm oynatmayı bloklamaz.
- **Sıfır ayar:** Client warm token'ı AppImage, deb, rpm ve Arch paketlerine
  derleme sırasında gömülür. Admin token istemciye gömülmez; `/admin/power`
  yalnızca admin tokenı ile çalışır. Token `VEILZON_CLIENT_WARM_TOKEN` veya
  `~/.config/kon/client_warm.env` ile override edilebilir.
- **Erken EOF dayanıklılığı:** Yayın erken biterse oynatıcı bunu normal bitiş
  saymaz; aynı kaynağı kaldığı konumdan bir kez yeniden dener, olmazsa yedek
  kaynağa geçer. EOF anında konum/süre/önbellek tanılama logu yazılır.

# Changelog — v1.5.0.0006

- **Klasörlü bucket yolu:** VeilzonSubs dosyaları artık `K-On!/S2-xx.mkv` klasör yoluyla isteniyor; worker 404’ü düzeltildi.
- **Yeni kaynak adresi:** VeilzonSubs artık `https://veilzonsubs.yasar-123-sevda.workers.dev/` üzerinden çalışıyor; eski `serveousercontent.com` adresi geriye dönük tanınmaya devam ediyor.
- **MKV chapter'larından intro/outro:** VeilzonSubs dosyalarındaki chapter
  işaretleri okunuyor; isimli (`Opening/Ending`) veya konumsal (~90 sn OP/ED)
  eşleme ile intro/outro atlama hem gömülü hem harici oynatıcıda çalışıyor.
- **Offline skip:** İndirilen MKV'lerde chapter'lar dosyayla birlikte
  geldiği için çevrimdışı da intro/outro çalışıyor. Chapter'sız indirmeler
  için API planı arka planda kaydediliyor; yerel oynatma artık skip planı
  için ağ beklemiyor.
- **İndirilenler çekmecesi:** Silme sonrası klasör açık/kapalı durumu ve
  arama metni korunuyor; çekmece kapanmıyor.
- **Toplu silme:** İndirilenlerde seçim modu, tümünü seçme ve seçilenleri
  silme eklendi. Silme sırasında spinner gösteriliyor; tamamlanmış video
  dosyaları da diskten kaldırılıyor.
- **Sürüm:** Dört parçalı sürüm biçimi `1.5.0.0004` ile devam ediyor.

# Changelog — v1.5.0

- **Kaynak sabrı:** Gömülü oynatıcı artık ilk açılışta ayarı 8 saniyeye
  kırpmıyor; normal kaynaklarda seçilen süre, VeilzonSubs'ta en az 45 saniye
  bekleniyor. mpv'nin ağ zaman aşımı da aynı değerden türetiliyor.
- **Geç açılan kaynak:** Zaman aşımı sonrası takılı kalan spinner ve “Bölüm
  hiçbir kaynakta açılamadı” hatası düzeltildi; kaynak geç de açılsa ilk kare
  geldiğinde yükleme göstergesi ve hata temizleniyor.
- **İndirme kalitesi:** 1080p isteği artık sessizce 720p'ye düşmüyor; kalite
  doğrulanamıyorsa indirme net hata veriyor. Boş kalite etiketi istenen
  kaliteyle yanlışlıkla doldurulmuyor.
- **VeilzonSubs indirme:** K-On OVA bölümleri indirme listesinde VeilzonSubs
  olarak görünüyor; 1080p dosya doğrudan indiriliyor, kalite ölçümü
  atlanıyor ve dosya `.mkv` uzantısıyla kaydediliyor.
- **Kaynak seçici:** VeilzonSubs için 5 yıldız yerine “Yeni” etiketi
  gösteriliyor; üzerine gelince kaynağın yalnızca bu istemcide bulunduğu ve
  geliştirici tarafından hazırlandığı açıklanıyor.
- **Sürüm altyapısı:** 1.5.0'dan sonraki sürümler dört parçalı olacak
  (`1.5.0.0004`); `VERSION` dosyası ve derleme zamanı enjeksiyonu eklendi.

# Changelog — v1.4.9

- **VeilzonSubs kaynağı:** K-On! OVA (S1 OVA) ve K-On!! (S2 1–26 + S2 OVA)
  bölümleri oynatılırken kaynak/fansub seçicide görünür. Sabit yönlendirici
  üzerinden doğrudan MKV açılır; 1080p HEVC, Japonca ses ve gömülü Türkçe ASS
  altyazı. Katalog 5 dk cache'li; eksik dosyada “degraded” işaretlenir.
- **Altyazı:** VeilzonSubs MKV'lerindeki gömülü Türkçe ASS track'i mpv
  tarafından otomatik seçilir ve açılışta görünür.
- **Klipler rafı:** Spoiler katmanı kart sınırlarına kilitlendi, kart
  genişlikleri eşitlendi ve rafın alt boşluğu azaltıldı. Raf artık fareyle
  basılı tutup sürüklenerek kaydırılabilir.

# Changelog — v1.4.8

- **Klipler:** Ana sayfaya topluluğun paylaştığı 9:16 klipler için yatay raf
  eklendi. Spoiler klipler kapalı açılır; karta tıklayınca klip, gömülü
  oynatıcıda yalnızca kendi süresi kadar oynatılır. Geçmiş/ilerleme kaydı
  oluşturmaz.
- **Discord Birlikte İzle:** Oda aktifken gönderilen zengin varlık artık
  `instance=true` içeriyor; bazı Discord istemcilerinde görünmeyen “Katıl”
  düğmesi düzeltildi. Join secret üretilemezse nedeni loglanıyor.
- **Birlikte İzle kapanışı:** `Bye` gönderildikten sonra yazma ucu kapatılıyor
  ve yazma işlemlerine 2 sn timeout konuyor; oda kapanınca misafir tarafı
  takılmadan kapanıyor.

# Changelog — v1.4.7

- **Birlikte İzle senkronu:** Misafir oynatıcı artık host oynarken otomatik
  başlar. Pause/play otoritesi host'ta kalır; seek sonrası yeniden bufferlanma
  kısa hız düzeltmesiyle kapatılır ve 3 saniyelik seek döngüsü oluşmaz.
- **Birlikte İzle kapatma:** Host oynatıcıyı kapatınca veya odadan ayrılınca
  misafirlerdeki oynatıcı da kapanır.
- **Bölüm listesi:** Liste en fazla 15 dakika önbellekte tutulur; yeni
  **Bölümleri Yenile** düğmesi önbelleği atlar. Yeni bölüm algılandığında açık
  bölüm sayfası ve takip bildirimi otomatik tazelenir.
- **Arch güncellemesi:** Paket dosyası çakışması hatalarında uygulama artık
  bunun AnimeciX kaynaklı olmadığını ve çakışan paketin nasıl bulunacağını
  açıklar.
- **AppImage ses:** Minimal libmpv derlemesine ALSA çıkışı ve AC3/E-AC3/DTS/
  TrueHD/PCM ses decoderları eklendi; `--check-libmpv` AO listesini gösterir.

# Changelog — v1.4.6

- **Birlikte İzle:** Gömülü oynatıcıda en fazla 4 kişilik senkron odalar.
  Host oynatmayı yönetir; misafirlerde oynat/duraklat, seek ve bölüm
  değiştirme kilitlenir, oynatıcı host'un konumuna otomatik hizalanır.
- **Yggdrasil mesh:** `yggstack` yardımcısı paketlerle birlikte gelir; host ve
  misafirler NAT arkasından doğrudan birbirine bağlanır. Video ağdan geçmez;
  yalnızca senkron, sohbet ve `V` ile bas-konuş ses taşınır.
- **Oda sohbeti ve ses:** Oyuncu üst barından açılan sohbet; 16 kHz mono PCM
  bas-konuş. Hesap veya ödeme gerekmez.
- **Uygulama seviyesinde oda:** Oda lobisi oynatıcı kapansa da açık kalır;
  yeni misafirler son sohbeti ve host'un o anki içeriğini görür.
- **Performans:** API yanıtları artık sıkıştırılıyor; bölüm listeleri ve ana
  sayfa çok daha az veri indiriyor. Uzun serilerde bölüm listesi açılışı
  belirgin şekilde hızlandı.
- **Dayanıklılık:** Boş veya hatalı bölüm listesinde gereksiz film sayfası
  taraması yapılmıyor; tekrarlanan ağ istekleri ve eski yanıtların sayfayı
  ezmesi engellendi.
- **İndirmeler:** aria2 daemon'ının eşzamanlı indirmelerde erken kapanmasına
  yol açan yarış düzeltildi.

# Changelog — v1.4.5

- **Yedekleme:** Ayarlar → Veri Yönetimi'nden ayarlar, izleme verileri ve
  yayın takibi tek JSON dosyasına dışa aktarılabilir. Gizli alanlar ve cihaza
  özel yollar yedeğe girmez.
- **İçe aktarma ve geri dönüş:** Yedek önizlendikten sonra **Tam Geri Yükle**
  veya **Birleştir** seçilebilir. Son 5 otomatik yedek listelenir ve tek tıkla
  geri yüklenebilir; her işlem öncesi yeni bir güvenlik yedeği alınır.
- **Güvenli kaldırma:** **Uygulamayı Kaldır (Verileri Koru)** paketi/uygulamayı
  kaldırır ama veri ve yedekleri silmez. **Tüm Verileri Sıfırla** yalnız canlı
  veriyi temizler; otomatik yedekleri korur.
- **Yayın Takibi:** Bildirimler artık yayın takvimi tarihine değil, takip
  edilen yapımların **bölüm listesine** göre verilir. Takvimdeki geçici veya
  gece yarısı tarihleri erken bildirim üretmez. Masaüstü bildirimi gönderilmiş
  ama uygulamada gösterilmemiş bölümler, uygulama açılınca bir kez gösterilir;
  eksik autostart girdisi de açılışta onarılır.

# Changelog — v1.4.4

- **Film ilerlemesi ve maraton:** İzlendi işaretlenen filmlerin ilerleme çubuğu
  anında doluyor ve bu durum yeniden açılışta korunuyor. Maraton listesinde
  filmler de tamamlandı sayılıyor; tamamlanan filmi geri almak için onay
  kutusunu kullanabilirsin.
- **Donanım Hızlandırma:** Ayarlar → Görüntü İyileştirme altına eklendi.
  Varsayılan **Kapalı (yazılım)** gömülü oynatıcıdaki mevcut akıcı davranışı
  korur; CPU yükü veya 4K/HEVC'de takılma olursa **Otomatik (donanım)**
  seçilebilir. Ayar gömülü ve harici mpv için geçerlidir; altındaki açıklama
  kasma/siyah görüntü durumunda ne yapılacağını anlatır.
- **Gradyan temalar:** Aurora, Gün Batımı ve Neon eklendi; tema listesi
  sekiz koyu seçeneğe çıktı.
- **Bazı kullanıcı iyileştirmeleri.**

# Changelog — v1.4.3

- **Oynatıcı kısayolları:** Tuş odağı oynatıcı dışına kaçsa veya seek çubuğu
  ya da bir düğme odaklansa bile Space, ←/→, ↑/↓, F, A, S/E, N/P çalışır.
  Kısayol denetleyicisi pencere yakalama fazına taşındı; popover kapanınca
  odak videoya döner.
- **Ekran uykusu:** Oynatma sırasında ekranın kararması/uykuya girmesi
  engellenir (GTK/portal inhibit). Video bitince veya oynatıcıdan çıkınca
  engel bırakılır.
- **Yayın Takibi durumu:** "Son kontrol" satırı artık canlı güncellenir.
  GUI'nin yaptığı kontroller ayrı `ui-status.json` dosyasına yazılır;
  "Şimdi Kontrol Et" sonucu en geç 2 saniye içinde yansır ve eski daemon
  durumuyla yeni GUI kontrolünden en yenisi gösterilir.

# Changelog — v1.4.2 (güncel sürüm notları)

- **Takvim görünümü:** Kapaklar artık başlığın solunda ve 16:9 oranında
  kırpılarak gösteriliyor; satır düzeni ve kapak oranı düzeldi.
- **Bölüm çekmecesi ipucu:** Çok bölümlü bir yapıda oynatma başladıktan
  20 saniye sonra sağ kenarda "Bölümler →" ipucu görünür. Çekmeceyi açınca
  bir daha gösterilmez.
- **Yayın takibi nasıl açılır:** Takvim'de yapımı bul → satırdaki zile bas →
  Ayarlar → Yayın Takibi. "Uygulama Kapalıyken Bildir" arka plan takipçisini
  oturum açılışında başlatır; "Şimdi Kontrol Et" elle dener. Aynı zile tekrar
  basmak takibi ve bekleyen bildirimi iptal eder.
- **Sürüm notları:** 1.4.1'deki takvim araması, kopya kayıt temizliği ve
  bildirim dayanıklılığı korunuyor.

# Changelog — v1.4.1 (güncel sürüm notları)

- **Yayın takvimi araması ve kopya temizliği:** Ad, alternatif ad, bölüm adı
  ve `S01E07` biçimiyle arama. Aynı yapımın TMDB/AniList kopyaları bölüm
  verisi olan kayıtta birleşiyor; farklı gün veya sezon/bölüm satırları
  korunuyor.
- **Yapım takibi:** Takvim satırından veya başlık detayından takip. Uygulama
  açıkken yeni bölüm uygulama içi toast ile, kapalıyken hafif
  `animecix-calendar` arka plan takipçisiyle sistem bildirimi olarak gelir.
- **Bildirim dayanıklılığı:** Ekran kilitli, oturum yok veya bildirim servisi
  kapalıysa kayıt bekler ve sonraki kontrollerde tekrar denenir. Aynı bölüm
  bir kez bildirilir; ilk takipte geçmiş bölümler toplu gönderilmez.
- **Ayarlar → Yayın Takibi:** Ana anahtar, 15/30/60 dakika kontrol aralığı,
  uygulama kapalıyken bildirim (autostart), canlı durum ve "Şimdi Kontrol Et".
- **Paketleme:** deb/rpm/Arch/Flatpak/AppImage yeni takipçi ikilisini taşır.
  Kaldırmada autostart girdisi ve çalışan takipçi temizlenir. Flatpak'ta
  otomatik başlatma, portal desteği gelene kadar kapalıdır.

# Changelog — v1.4.0

- **Uygulama içi oynatıcı varsayılan oldu:** libmpv + GtkGLArea tabanlı gömülü
  oynatıcı; harici mpv Ayarlar'dan seçilebiliyor. Lowell benzeri krom, 10 sn
  sonra gizlenen şarkı/atla kartları ve tek ok geri düğmesi eklendi.
- **Kaynak ve çeviri seçimi:** Fansub, host ve kalite tek menüde; seçilen
  fansub yeniden çözülüyor. Mega.nz kaynakları yerel AES-CTR proxy ile
  oynatılıyor; başarısız kaynakta otomatik yedeğe geçiliyor.
- **Bölümler ve atlama:** Oynatıcı içi bölüm çekmecesi, önceki/sonraki bölüm,
  intro/outro atlama ve şarkı kartı eklendi. Otomatik sonraki bölüm açıkken
  outro'yu otomatik atlama ve seçili kaynakta plan yoksa diğer kaynaklardan
  plan çözme desteği var.
- **Oynatma deneyimi:** Oynatma çubuğunda önbellek doluluk göstergesi,
  oynatma butonunda yükleme dönengeci, seek sırasında geri bildirim,
  0.5x–2.0x hız ve sağ tık menüsünden ekran görüntüsü/video bilgisi/indirme.
- **Ayarlar ve ilk açılış:** Ayarlar Ortak / Gömülü Oynatıcı / Normal MPV
  olarak ayrıldı; modern welcome ekranı ve libmpv veya harici mpv kabul eden
  bağımlılık kontrolü eklendi.
- **Kısayollar:** F1 paneli gömülü oynatıcı tuşlarıyla güncellendi
  (Space, ←/→, ↑/↓, F, A, S/E, N/P, M, Shift+M).
- **Bölüm listeleri:** Birden fazla sezonu olan yapımlarda 2. sezon ve
  sonrası için gerçek bölüm adları gösteriliyor.
- **Tanıtım videoları:** Sürüm notlarına sağ tık menüsü, fansub/kalite seçimi
  ve oynatma hızını gösteren üç kısa video eklendi.
- **Paketleme:** AppImage minimal FFmpeg + mpv ile ~23 MB'a indirildi;
  sistem mpv'si gerekmiyor. CI'da ikon, shader, libmpv ve oynatıcı smoke
  testleri çalışıyor.

# Changelog — v1.3.5

- **Flatpak oynatma düzeltmesi:** mpv'nin ytdl desteği olmayan derlemelerinde
  `--ytdl-format` argümanı ölümcül hataya yol açıyordu; doğrudan video
  URL'leri için gereksiz olan argüman kaldırıldı.

# Changelog — v1.3.4

- **Güvenlik güncellemeleri:** TLS sertifika doğrulaması (rustls-webpki,
  webpki-roots), tokio ve zstd bağımlılıkları güncellendi; yeni RustSec
  duyuruları kapatıldı.
- **Flatpak mpv düzeltmesi:** mpv 0.36'daki `m_option_value` union
  başlatma hatası (GCC 15/glibc 2.42'de `mpv --version` çökmesi) upstream
  düzeltmesiyle giderildi; `mpv --version` ve kısa video oynatma CI'da test ediliyor.
- **Flatpak CI güvenilirliği:** Cache'ten gelen eski kurulum temizlenerek
  her zaman yeni build'in test edilmesi sağlandı.

# Changelog — v1.3.3

- **Flatpak'ta otomatik güncelleme:** Uygulama açılışta Flatpak deposunu
  denetler; yeni sürüm varsa tek tıkla güncelleme başlatılır, polkit izni
  istenir ve uygulama yeniden başlar.
- **Fedora COPR deposu:** `sudo dnf copr enable veilzon/animecix` ile kurulum
  ve `sudo dnf upgrade animecix` ile güncelleme.
- **Ortak güncelleme akışı:** Flatpak, deb ve rpm güncellemeleri aynı gömülü
  betik üzerinden yürütülür; yetki istemi korunur.

# Changelog — v1.3.2

- **Flatpak desteği:** AnimeciX artık kendi Flatpak depomuzdan tek komutla
  kuruluyor. `flatpak install --from https://veilzon.github.io/animecix-flatpak/animecix.flatpakref`
  ile kur, `flatpak update` ile güncelle. Flathub'a gönderim yok; uygulama
  bizim depomuzdan, yalnızca GNOME runtime'ı Flathub'dan geliyor.
- **Flatpak'ta Discord ve indirme:** Discord Rich Presence sandbox içinde
  çalışıyor; indirme klasörüne ve seçtiğin klasörlere erişim var.
- **Flatpak entegrasyonu:** Masaüstü kısayolunu ve güncellemeleri Flatpak
  yönetiyor; uygulama içi güncelleme ve sistemden kaldırma yerine
  `flatpak update` / `flatpak uninstall` yönlendirmesi gösteriliyor.

# Changelog — v1.3.1

- **Discord Rich Presence eklendi:** Discord'da izlediğin anime/film ve
  bölüm bilgisi görünüyor. Varsayılan olarak açık; normal, Flatpak, Snap ve
  Vesktop/Vencord kurulumlarını otomatik buluyor, Ayarlar → Discord'dan
  kapatılıp socket yolu değiştirilebiliyor. Süre/geri sayım gösterilmiyor.
- **Geçmişte göreli zaman:** izleme geçmişinde “Az önce”, “5 dk önce”,
  “2 gün önce” gibi etiketler görünüyor.
- **Sistem paketi entegrasyonu:** deb/rpm kurulumlarında masaüstü kısayolu
  paket tarafından yönetiliyor; gereksiz “Kur/Güncelle” düğmesi kaldırıldı.
  “Sistemden kaldır” artık paketi native paket yöneticisiyle kaldırıyor.
- **Hızlı güncelleme indirmesi:** GitHub'dan indirilen AppImage/deb/rpm
  güncellemeleri paralel parçalarla indiriliyor; sunucu desteklemezse tek
  bağlantıya düşülüyor.

# Changelog — v1.3.0

- **İstatistikler sayfası eklendi:** izlediğin anime ve bölüm sayısı,
  tahmini izleme süresi, en çok izlediğin animeler, sezon dağılımı ve
  son 8 haftanın izleme ritmi grafiklerle görülebiliyor. Filmler bölüm
  veya sezon sayılmıyor; anime sayısının yanında ayrı film sayısı
  gösteriliyor.
- **İndirilen bölümler öncelikli:** indirdiğin bölüm normal listeden
  açıldığında yerel dosyadan oynatılıyor; sonraki/önceki geçişlerde de
  öncelik veriliyor.
- **Bölüm listesinde indirildi işareti** ve **sağ tıkla indirme** eklendi.
- **Yerel bölümlerde intro/outro atlama:** indirilmiş bölümlerde de
  `s`/`e` ile atlama çalışıyor.
- **İzlendi işareti:** izlendi olarak işaretlenen bölümün ilerleme
  çubuğu anında doluyor; eski işaretler de aynı şekilde görünüyor.
- **Bellek toparlama:** MPV kapandıktan sonra uygulama kapak ve geçici
  önbellek belleğini toparlıyor.
- **Tam ekran düzeltmeleri:** tam ekrana geçince kapaklar artık anında
  büyüyor; F11/Esc ile tam ekrandan çıkış daha güvenilir; uygulama ikinci
  kez açıldığında yeni pencere oluşmuyor.
- **Kapak yerleşimi:** geniş pencerelerde kapaklar boşluğu dolduruyor,
  gereksiz küçük kalmıyor.

# Changelog — v1.2.7

- Ana sayfada arama çubuğu öne çıkan alanın üstüne taşındı; yazıp
  Enter'a basınca arama açılır.
- Oynatıcıda Ctrl + Sağ Ok ile sonraki bölüme geçilir.
- Yinelenen bölüm kayıtları teklenir; sonraki/önceki bölüme geçerken
  takılma olmaz.
- Kapak yüklemesi aksarsa sıra kendini toparlar, boş kapak kalmaz.

# Changelog — v1.2.6

## Öne çıkanlar

- **Hesap sistemi:** giriş/çıkış, profil sayfası; favori, konum ve geçmiş
  siteyle çift-yön eşitleniyor. Açılışta sessiz senkron, oturum düşünce
  uyarı.
- **Sonraki/önceki bölüm:** mpv içinde `n`/`p` ile geçme (her zaman açık).
  Ayarlardan otomatik sonraki bölüm açılabilir (varsayılan kapalı).
- **Müzik düzeltmesi:** şarkı bilgisi artık gömülü varsayılan sırla imzalı
  çekiliyor — müzikli kayıtlarda üstte şarkı katmanı, `Shift+M` ile
  tarayıcıda açma, mpv OSD'sinde şarkı adı.

## Eklenenler

- **Otomatik sonraki bölüm anahtarı** (Oynatıcı Ayarları).
- **CI kapıları:** fmt, clippy, ölü-kod, bağımlılık ve güvenlik denetimi
  + test kapsamı eşiği.
- `gio` bağımlılığı atıldı, AppImage inceldi.

## Kaldırılanlar

- Yok (kullanıcıya dönük kaldırma yok).

## Bilinen durum

- İntro/outro/müzik verisi tau-video most-sought küratör havuzundan gelir;
  AniSkip (api.aniskip.com) kullanılmıyor. Havuzda müzik satırı olmayan
  kayıtlarda (örn. Frieren S1) şarkı görünmez — sunucu verisi.
- Avatar/banner yükleme canlı doğrulandı ama bu ağaçta kapalı
  (yerel mod saplaması).

# Changelog — v1.2.5 → v1.2.6

## Öne çıkanlar

- **Ana sayfa donma düzeltmesi:** kapak JPEG decode + Bilinear scale artık arka-plan
  işçisinde yapılıyor; ana sayfa açılırken UI bloklanmıyor.
- **Ana sayfaya hero eklendi:** iskelet (skeleton) yükleme, bölümü/filmi doğrulanmış
  animeler öneriliyor, tam genişlik + 1280px kapak.
- **Haberler , Yayın Takvimi ve Keşfet sayfası eklendi:** AnimeciX API ile güncel haberleri ve yayın takvimini takip edebilirsiniz. Keşfet ile yeni animeler keşfediğ izleyebilirsiniz.
- **Arayüz ölçeği serbest oldu:** %100–%125 arası serbest değer (eski %150 tavana çekilir).

## Eklenenler
#### En Önemli Değişiklik: 
- Arayüz baştan aşağı Lowell'in katkıları sayesinde değiştirildi. Daha fazla bilgi için reposuna bakabilirsiniz: https://github.com/Lowell137/animecix-linux

- **Yan ray (sidebar) + daraltma:** sayfalar arası tek tıkla geçiş, daraltınca sadece ikonlar kalır.
- **Arama dialogu:** yazarken bekleyip arar, Enter ilk sonuca gider.
- **Headbar hızlı arama hapı:** üst çubuktan direkt arama, yazınca sonuç penceresi açılır.
- **Devam rafı:** kaldığın bölümler ana sayfada, tek tıkla detaya gidersin.
- **Sayfalı raflar:** uzun listeler sayfa sayfa gezilir, sayaç gösterir.
- **Puan hapı:** detayda TMDB puanı rozet olarak görünür.
- **Sezon ve izlendi filtreleri:** sezona ve izleme durumuna göre süzme.
- **Detay sekmeleri:** Bölümler canlı; Ekip / Benzerler / İncelemeler yakında.
- **Yayın Takvimi:** gün gün yeni bölümler.
- **Keşfet:** tür ve sıralama filtreleriyle tarama, büyük kapaklarla.
- **F1 kısayollar penceresi** ve **F11 tam ekran.**
- **Kuantum responsive kartlar:** pencere büyüyünce kartlar da büyür.
- **Poster-lift hover:** üzerine gelince poster hafifçe kalkar.
  
### DİĞER EKLENEN ŞEYLER
  
- Sürüm-notları popup'ı (changelog).
- Gömülü Adwaita ikonları (GitHub master, 59 SVG) + Adwaita tema kilidi
  + `--check-icons` tanı bayrağı.
- Kapak kalite ayarı etkisine zorunlu önbellek-temizleme popup'ı

## Kaldırılanlar

- Evdeki ortadaki hızlı-arama hapı (headbar hapı duruyor).
- Sayfalar menüsü (`tools_menu`) ve hover-play overlay'i.
- Kapak boru hattından zstd sıkıştırması (ham bayt). 
