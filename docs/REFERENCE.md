# Başvuru

[← README](../README.md)

## Klavye Kısayolları

| Kısayol | İşlev |
|---|---|
| `F1` | Kısayollar penceresini aç |
| `F11` | Tam ekran |
| `Ctrl+K` | Komut asistanını aç (masaüstü; Ayarlar'dan değiştirilebilir) |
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
| `Shift+M` | Uygulama içi oynatıcıda çalan şarkıyı tarayıcıda aç (harici oynatıcıda `M`) |
| `Ctrl+RIGHT` | Yalnızca harici oynatıcıda sonraki bölüm |
| `Esc` | Tam ekrandan / maximize'dan çık; komut asistanı çalışıyorsa durdur, değilse pencereyi kapat |

Bölüm hızlı araması, ana arama ve komut asistanı kısayolu *Ayarlar* ekranından
değiştirilebilir; oynatıcı tuşları sabittir.

## Verilerin Saklandığı Yerler

Ayarlar, izleme geçmişi, indirmeler, takip listesi ve yedekler şurada tutulur:

```
~/state.json                              # izleme geçmişi, favoriler, maraton, ilerleme
~/.local/share/animecix/settings.json     # ayarlar
~/.local/share/animecix/downloads.json    # indirme kuyruğu
~/.local/share/animecix/follow/           # takip listesi ve bildirim kayıtları
~/.local/share/animecix/backups/          # son 5 otomatik yedek
~/.cache/animecix/                        # geçici dosyalar ve kapak önbelleği
~/.cache/animecix/updates/                # indirilen güncellemeler
```

### Yedekleme ve geri yükleme

**Ayarlar → Veri Yönetimi → Verileri Dışa Aktar** ile ayarlar, izleme verileri
ve yayın takibi tek bir yedek dosyasına kaydedilir. Gizli bilgiler ve cihaza özel yollar yedeğe girmez.

**Verileri İçe Aktar** ile bir yedek seçilir; özetin ardından **Tam Geri Yükle**
veya **Birleştir** seçilebilir. Her iki modda önce mevcut durum otomatik
yedeklenir. **Önceki Yedekler** bölümü son 5 otomatik yedeği listeler ve tek
tıkla geri yüklemeyi sağlar; **Tüm Yedekleri Sil** ile otomatik yedekler
kaldırılabilir.

**Tüm Verileri Sıfırla** canlı verileri, indirme kuyruğunu ve önbelleği siler;
otomatik yedekleri korur ve sıfırlama öncesi ayrıca güvenlik yedeği alır.

**Uygulamayı Kaldır (Verileri Koru)** uygulamayı kaldırır; izleme
geçmişi, ayarlar, takip listesi ve yedekler korunur. Flatpak'ta kaldırma
komutu terminalde gösterilir.
