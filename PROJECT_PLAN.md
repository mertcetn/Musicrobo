# Musicrobo — Detaylı Mimari ve Proje Planı

> **Amaç:** Windows öncelikli (Linux, macOS ve ileride Android Live Wallpaper destekli), oynatıcıdan bağımsız (Spotify Desktop, tarayıcıda YouTube/YT Music, Apple Music veya yerel oynatıcılarla otomatik uyumlu), düşük GPU tüketimli, masaüstü simgelerinin arkasında ama kullanıcının kendi duvar kağıdının üzerinde çalışan modüler widget, özelleştirilebilir özel şekilli (custom shape) ses görselleştirici ve kinetik şarkı sözü (kinetic lyrics) uygulaması.

---

## 1. Ürün Vizyonu ve Temel Gereksinimler

1. **Masaüstü Katmanlama (Desktop Layering):**
   - Kullanıcının mevcut statik veya dinamik duvar kağıdını **ezmeden** üstünde, masaüstü simgelerinin (`SHELLDLL_DefView`) ve pencerelerin **altında** şeffaf bir katman olarak çalışır.
   - Kilitli modda tamamen tıklama geçirgen (**click-through**), "Düzenleme Modu"nda (Edit Mode) sürükle-bırak, boyutlandırma, hizalama ve şekil düzenlemeye izin verir.
2. **Modüler Widget Mimarisi:**
   - Her bileşen bağımsız özelleştirilebilir bir widget'tır:
     - **Audio Visualizer Widget:** Radyal, çizgisel, dalga, parçacık veya kullanıcının kendi çizdiği/içe aktardığı SVG/Bezier eğrisi boyunca şekillenen spektrum.
     - **Kinetic Lyrics Widget:** Düz satır akışı yerine; kelimelerin önemine/ritmine/vurgusuna göre farklı boyut, kalınlık, konum ve parlaklık efektleriyle belirdiği dinamik tipografi motoru.
     - **Playback Controls & Progress Widget:** Oynat/duraklat/önceki/sonraki, süre sayacı, ilerleme çubuğu, albüm kapağı, saat/tarih gibi eklenip çıkarılabilen widget'lar.
3. **Oynatıcıdan Bağımsız (Player-Agnostic) Evrensel Uyumluluk:**
   - Kullanıcı müzik dinlemek için kendi tercih ettiği uygulamayı/tarayıcıyı (Spotify Desktop, Chrome/Edge/Firefox üzerinde YouTube & YouTube Music, Apple Music, foobar2000 vb.) kullanmaya devam eder; Musicrobo dahili ağır bir medya oynatıcı barındırmaz.
   - Çalan şarkı bilgisi, albüm kapağı ve zaman çizelgesi doğrudan **OS Media Session API'leri** üzerinden alınır; ses spektrumu ise yalnızca aktif müzik uygulamasının sürecini (PID) dinleyen **Per-Process Loopback** ile yakalanır.
4. **Düşük GPU / CPU Bütçesi:**
   - Arka planda sürekli çalışan katman **tarayıcı/WebView çalıştırmaz**; tek bir paylaşımlı Rust + `wgpu` GPU bağlamı kullanır. Sessizlikte veya tam ekran oyun/uygulama açıkken **0 FPS** uyku moduna geçer.

---

## 2. Önerilen Teknoloji Stack'i ve Gerekçeleri

Araştırma bulgularına göre (Electron/WebView2 bellek yükü, Spotify 2024–2026 API kısıtlamaları, Win11 24H2 `Progman` mimarisi ve gelecekteki Android `WallpaperService` hedefi) en doğru mimari **Hibrit İki Süreçli (veya Ayrık Render) Yapı**dır:

### A. Çekirdek Katman: Rust + `wgpu` (Her Zaman Açık Masaüstü Render Motoru)
| Katman | Seçilen Teknoloji / Crate | Neden Bu Seçim? |
|---|---|---|
| **Dil & Çekirdek** | **Rust** | Sıfır GC duraksaması, düşük RAM (~15–35 MB), Win32/macOS/Linux/Android FFI uyumu, tek binary. |
| **GPU Soyutlama** | **`wgpu`** (DX12 / Metal / Vulkan) | Windows'ta DirectComposition (`DxgiFromVisual`), macOS'ta Metal, Linux'ta Vulkan ve ileride Android `WallpaperService` üzerinde **aynı WGSL shader kodunu** çalıştırır. |
| **Pencere & Olay Döngüsü** | **`winit`** + platform Win32/Cocoa/Wayland köprüleri | Masaüstü katmanına özel pencere bayrakları (`SetParent`, `NSWindow.Level`, `zwlr_layer_shell_v1`). |
| **Kinetik Tipografi (Lyrics)** | **`cosmic-text`** (shaping/layout) + **MSDF Glyph Atlas** + **WGSL Shader** | Standart bitmap atlaslar dinamik font büyütmede bulanıklaşır veya CPU atlasını patlatır. MSDF (Multi-channel Signed Distance Field), kelimelerin her karede **sıfır bulanıklık ve sıfır CPU yeniden rasterizasyonu** ile büyümesini, yaylanmasını (spring) ve glow almasını sağlar. |
| **Özel Şekil & SVG Pipeline** | **`usvg`** + **`kurbo`** + **`lyon`** | Kullanıcının yüklediği SVG veya çizdiği Bezier yollarını (`kurbo::BezPath`) yay uzunluğu (`ParamCurveArclen`) boyunca eşit örnekler, teğet/normal vektörleriyle FFT çubuklarını herhangi bir özel şeklin etrafına sarar. |
| **Ses Analizi (DSP / FFT)** | **`rustfft`** / **`realfft`** + Hann/Blackman pencereleme | Düşük gecikmeli spektrum, logaritmik frekans bandı gruplama (sub-bass / bass / mid / treble), vuruş (beat/onset) tespiti ve EMA yumuşatma. |
| **Ayarlar & Şekil Editörü UI** | **Tauri v2 (React + TypeScript)** *(İsteğe Bağlı / On-Demand)* | Widget'lar çalışırken WebView2 açılmaz (0 RAM/GPU yükü). Kullanıcı ayarları, widget yerleşimini veya özel şekil editörünü açtığında Tauri arayüzü devreye girer; kapatıldığında bellekten tamamen düşer. |

> **Neden Widget'lar İçin Pure Electron / Tauri WebView Değil?**
> WebView2/Chromium her örnekte çoklu süreç (Manager, GPU, Renderer, Utility) başlatarak **~100–300 MB+ RAM** tüketir ve Win11 24H2'de `Progman` içi şeffaf katmanlamada DWM kompozisyon / readback riskleri taşır. Buna karşılık tek bir `wgpu` yüzeyi tüm widget'ları tek GPU cihazında (shared device & queue) çizerek hem GPU yükünü minimize eder hem Android'e doğrudan taşınır.

---

## 3. Platform Bazlı Masaüstü Katmanlama (Simgelerin Arkası, Duvar Kağıdının Üstü)

### 3.1. Windows 10 ve Windows 11 24H2+ (Birincil Hedef)
Windows 11 24H2 ile Microsoft'un **"Raised Desktop"** mimarisine geçmesiyle klasik `WorkerW` yöntemi kırılmıştır:
- **Değişen Mimari:** `Progman` artık `WS_EX_NOREDIRECTIONBITMAP` kullanır; masaüstü simgelerini tutan `SHELLDLL_DefView` (`SysListView32`) `Progman` içinde `WS_EX_LAYERED` bir alt penceredir ve sistem duvar kağıdını tutan `WorkerW` dinamik bir alt pencereye dönüştürülmüştür.
- **Uygulanacak Yöntem:**
  1. `Progman` penceresine `SendMessageTimeout(hProgman, 0x052C, 0, 0, SMTO_NORMAL, 100, nullptr)` gönderilerek Raised Desktop hiyerarşisi uyandırılır.
  2. Monitör başına tek bir şeffaf `wgpu` overlay penceresi oluşturulur ve `SetParent(overlayHwnd, hProgman)` ile doğrudan `Progman` içine bağlanır.
  3. `SetWindowPos` ile Z-sırası **`SHELLDLL_DefView` altına** ve **alt `WorkerW` üstüne** yerleştirilir:
     ```text
     Progman (WS_EX_NOREDIRECTIONBITMAP)
     ├── SHELLDLL_DefView   (WS_EX_LAYERED — Masaüstü simgeleri [EN ÜST])
     ├── Musicrobo Canvas   (Şeffaf wgpu/DirectComposition yüzeyi [ORTA])
     └── WorkerW            (Kullanıcının mevcut duvar kağıdı [EN ALT])
     ```
  4. **Kilitli vs. Düzenleme Modu (Edit Mode):**
     - *Kilitli Mod:* `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT` aktif edilir.
     - *Düzenleme Modu:* `SHELLDLL_DefView` üstte olduğu için tıklamaları yakalar; bu nedenle Düzenleme Modu açıldığında `Musicrobo Canvas` geçici olarak `SHELLDLL_DefView` üstüne (veya geçici üst katman editör penceresine) alınır, `WS_EX_TRANSPARENT` kaldırılır; kullanıcı widget'ları sürükleyip düzenledikten sonra tekrar `SHELLDLL_DefView` altına geri gönderilir.
  5. **Gerekli Gün-1 PoC Testi:** Win11 24H2+ üzerinde `Progman` alt penceresi olarak `DxgiFromVisual` (`WS_EX_NOREDIRECTIONBITMAP`) + `CompositeAlphaMode::PreMultiplied` kombinasyonunun alt `WorkerW` duvar kağıdı üzerinde kusursuz alfa harmanlama yapıp yapmadığı (veya `WS_EX_LAYERED` köprüsü gerekip gerekmediği) ilk PoC adımında doğrulanacaktır.

### 3.2. macOS
- Pencere seviyesi: `NSWindow.Level(rawValue: Int(CGWindowLevelForKey(.desktopIconWindow)) - 1)` (duvar kağıdı `kCGDesktopWindowLevelKey` üstünde, masaüstü simgeleri `kCGDesktopIconWindowLevelKey` altında).
- `collectionBehavior = [.canJoinAllSpaces, .stationary]` ile tüm Spaces'lerde sabit kalır, Mission Control animasyonlarında dağılmaz.
- Kilitli modda `ignoresMouseEvents = true`.

### 3.3. Linux (X11 & Wayland)
- **Wayland (KDE KWin / wlroots):** `zwlr_layer_shell_v1` protokolünde `bottom` katmanı (`layer = 1`, duvar kağıdı olan `background = 0` katmanının üstü) kullanılır.
- **X11:** `_NET_WM_WINDOW_TYPE_DESKTOP` EWMH ipucu ve pencere yığınlama yönetimi kullanılır.
- **GNOME Mutter Kısıtı:** GNOME Mutter `wlr-layer-shell` protokolünü desteklemez. GNOME masaüstü desteği için ilerleyen fazda hafif bir **GNOME Shell Companion Extension** (IPC/Unix socket üzerinden widget koordinatı veya overlay köprüsü) gerekir; aksi halde standart pencere fallback'i kullanılır.

### 3.4. Gelecek Faz: Android Live Wallpaper
- `wgpu` çekirdeği aynen korunur. Kotlin tarafında `WallpaperService.Engine` içinde `SurfaceHolder.surface` JNI üzerinden Rust'a verilir -> `ANativeWindow_fromSurface` -> `raw-window-handle` (`AndroidNdkWindowHandle`) -> `wgpu::Backends::VULKAN` yüzeyi oluşturulur. `onVisibilityChanged(false)` ve `surfaceDestroyed` olaylarında yüzey güvenli şekilde durdurulur/serbest bırakılır.

---

## 4. Oynatıcıdan Bağımsız Medya Algılama ve Gerçek Zamanlı Ses Yakalama

### 4.1. Neden Dahili Spotify/YouTube Oynatıcı Yerine OS Entegrasyonu?
- **Spotify DRM & API Sınırları:** Spotify Web Playback SDK Widevine/FairPlay DRM kullandığından WebView içinde (özellikle macOS `WKWebView` / Linux `WebKit2GTK`'da) sorunsuz çalışmaz ve ham PCM verisi vermez; resmi Web API ise 2024–2026 döneminde Development Mode için 5 kullanıcı sınırına çekilmiştir.
- **YouTube BotGuard & Sıfır Sürtünme:** Kullanıcı zaten YouTube/YT Music'i kendi tarayıcısında (kendi eklentileri ve oturumuyla) veya Spotify Desktop'ı kendi bilgisayarında kullanmaktadır. Uygulama içi WebView/DRM yükü taşımadan **sadece görselleştirici + kinetik söz + kontrol widget'larına** odaklanmak hem RAM'i korur hem DRM/BotGuard riskini tamamen ortadan kaldırır.

### 4.2. Çözüm Mimarisi: OS Media Session + Otomatik Süreç Bazlı Loopback
```mermaid
flowchart LR
    subgraph Sources ["Kullanıcının Kendi Oynatıcıları"]
        S1["Spotify Desktop"]
        S2["Tarayıcı (YouTube / YT Music / Spotify Web)"]
        S3["Apple Music / foobar2000 / VLC"]
    end

    subgraph Capture ["Veri & Ses Yakalama (Rust Core)"]
        M["OS Media Session<br/>Win: SMTC | Linux: MPRIS2 | macOS: App/Browser Bridge"]
        A["Per-Process Loopback<br/>Win: WASAPI Process Loopback<br/>macOS: CoreAudio Process Tap<br/>Linux: PipeWire Node Link"]
    end

    subgraph DSP ["DSP & Sync Motoru"]
        FFT["RealFFT + Band Shaping + Beat Detect"]
        SYNC["Timeline Extrapolator<br/>LivePos = Pos + (Now - LastUpdate) * Rate"]
        LRC["LRCLIB + Yerel Cache + Opsiyonel CTC Align"]
    end

    S1 & S2 & S3 --> M
    S1 & S2 & S3 --> A
    A --> FFT
    M --> SYNC
    SYNC --> LRC
    FFT & LRC & M --> GPU["wgpu Tek Yüzey Widget Motoru"]
```

1. **Kontrol ve Metadata (Şarkı Adı, Sanatçı, Süre, Anlık Saniye, Albüm Kapağı):**
   - **Windows:** `GlobalSystemMediaTransportControlsSessionManager` (**SMTC**, `windows` / `smtc-suite` crate'leri). Spotify Desktop ve tarayıcılardaki YouTube/YT Music sekmelerini otomatik algılar; oynat/duraklat/ileri/geri/seek komutlarını iletir.
   - **Linux:** `zbus` üzerinden **MPRIS2** (`org.mpris.MediaPlayer2.Player`).
   - **macOS Notu:** macOS 15.4+ güvenlik sıkılaştırması (`MediaRemote.framework` kısıtı) nedeniyle `Spotify.app`/`Music.app` için AppleScript/ScriptingBridge kullanılır; tarayıcıdaki YouTube sekmeleri için Faz 4'te hafif bir opsiyonel tarayıcı eklentisi (Native Messaging / WebSocket) değerlendirilir.
2. **Sadece Müziği Dinleyen Gerçek Zamanlı Ses Yakalama (Per-Process Loopback):**
   - **Otomatik Süreç Eşleştirme:** SMTC'nin bildirdiği aktif medya oturumu (`SourceAppUserModelId` — örn. `Spotify.exe` veya `chrome.exe`) otomatik olarak hedef ses yakalama PID'sine bağlanır; kullanıcı isterse ayarlardan belirli bir uygulamayı sabitleyebilir veya genel sistem çıkışını seçebilir.
   - **Windows (Win10 Build 20348+ / Win11):** **WASAPI Process Loopback** (`ActivateAudioInterfaceAsync` + `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK` + `PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE`). Discord, oyun veya sistem bildirim seslerini visualizer'a karıştırmaz; sanal ses sürücüsü gerektirmez.
   - **macOS (14.2+):** **Core Audio Process Taps** (`CATapDescription` + `AudioHardwareCreateProcessTap`), izin reddi durumunda sessiz buffer dönmesi kontrolüyle birlikte.
   - **Linux:** **`pipewire-rs`** ile hedef ses düğümüne (`application.name`) doğrudan port bağlantısı.

---

## 5. Kinetik Şarkı Sözü (Kinetic Lyrics) ve Zamanlama Motoru

### 5.1. Şarkı Sözü Kaynakları ve Formatlar
- **Birincil Kaynak — LRCLIB (`lrclib.net`):** Ücretsiz, açık kaynak (Rust), API anahtarsız (`User-Agent` başlığı zorunlu), standart satır bazlı `.lrc` ve kelime zamanlamalı **Enhanced LRC (`.elrc`)** desteği sunar. Ayrıca istenirse kendi sunucunuzda barındırabileceğiniz resmi SQLite veritabanı dökümleri mevcuttur.
- **Desteklenen Formatlar:**
  - `LRC` (`[mm:ss.xx] Satır`)
  - `ELRC` (`[00:12.34] Kelime <00:12.50> kelime`)
  - `TTML` (`itunes:timing="Word"` kelime/hece zamanlamalı XML)
- **Zamanlama Senkronizasyonu (<50 ms hedefi):**
  - SMTC `Position` verisi anlık değil, `LastUpdatedTime` anındaki veridir. Her karede yerel monotonik saat ile ekstrapolasyon yapılır:
    $$\text{LivePosition} = \text{Position} + (\text{UtcNow} - \text{LastUpdatedTime}) \times \text{PlaybackRate}$$
  - `TimelinePropertiesChanged` (Win) ve `Seeked` (MPRIS2) olaylarında referans noktası sıfırlanır. Kullanıcı için ±50 ms ince kaydırma (offset slider) sunulur.
- **Düz Sözler İçin İsteğe Bağlı Yerel Hizalama (Opsiyonel Eklenti):**
  - Sadece düz metin (unsynced) söz bulunduğunda, raw Whisper (~20 ms token grid sapması nedeniyle) yerine isteğe bağlı indirilebilir bir **CTC Forced Alignment (`ctc-forced-aligner` / ONNX `wav2vec2` veya `MMS-300M`)** yan modülü ile kelime başlangıç/bitiş zamanları çıkarılabilir.

### 5.2. Kinetik Tipografi Motoru (Ekran Görüntüsündeki Efekt)
Hedeflenen görünümde (ekran görüntüsü: `"IF OUR LOVE'S INSANITY, WHY ARE YOU MY CLARITY?"`) sözler tekdüze kayan metin değil, **editoryal tipografik kompozisyonlar**dır:
1. **Anlamsal / Ritmik Vurgu Ayrıştırıcı (Phrase Layout Planner):**
   - Bir dize veya 2–3 satırlık cümle bloğu içindeki kelimeler otomatik skorlanır (kelime süresi uzunluğu, enerji/RMS zirvesi, noktalama/büyük kelime vurgusu veya ELRC kelime süresi):
     - Bağlaç/kısa kelimeler (`IF OUR`, `WHY ARE YOU MY`) → küçük ölçek (`0.6x`), ince/normal ağırlık, hafif soluk opaklık.
     - Odak kelimeler (`INSANITY,`, `CLARITY?`, `LOVE'S`) → büyük ölçek (`1.6x–2.2x`), kalın ağırlık (Bold/Black), vurgulu parlama (glow) veya kontrast renk.
2. **GPU MSDF Render & Animasyon:**
   - `cosmic-text` yalnızca kelime/harf dizilim koordinatlarını hesaplar.
   - Önceden veya talep üzerine üretilen **MSDF Glyph Atlas** üzerindeki harfler, instanced quad'lar olarak WGSL fragment shader'da `fwidth` + `smoothstep` ile çizilir.
   - **Animasyon Türleri (Preset + Özelleştirilebilir):**
     - *Pop & Spring Scale:* Aktif kelime anında yay fiziği (spring damper) ile büyür, odak yerleşir.
     - *Word-by-Word Reveal / Stagger:* Kelimeler zaman damgasında sırayla belirir; cümle bitince yumuşakça dağılır (fade + drift).
     - *Beat-Reactive Glow:* Bass vuruşunda vurgu kelimelerinin SDF kenar parlaması (halo) hafifçe nabız atar.

---

## 6. Özelleştirilebilir Özel Şekil (Custom Shape) Visualizer ve Widget Sistemi

### 6.1. Özel Şekil Motoru (`usvg` + `kurbo` + `lyon` + WGSL)
Kullanıcıların kendi visualizer şekillerini oluşturabilmesi için veri odaklı bir vektör/shader hattı kurulacaktır:
1. **Hazır & İçe Aktarılan Şekiller:**
   - **Hazır Parametrik Şekiller:** Radyal Daire (ekran görüntüsündeki albüm kapağı etrafı spektrum), Çift Ayna Çizgi, Çokgen/Yıldız, Dalga Şeridi (Waveform Ribbon).
   - **Kullanıcı Çizimi & SVG İçe Aktarma:** Kullanıcı, Tauri içindeki **Shape Studio**'da Bezier noktaları çizerek veya `.svg` dosyası sürükleyip bırakarak kendi kapalı/açık yolunu oluşturur.
2. **Eğri Boyunca FFT Eşleme (`kurbo`):**
   - `usvg` ile normalize edilen SVG yolu `kurbo::BezPath`'e dönüştürülür.
   - `ParamCurveArclen` (`arclen` / `inv_arclen`) ile yol **eşit aralıklarla N örneğe** (örn. 64, 128 veya 256 FFT bandı) bölünür.
   - Her örnek noktasında `eval(t)` ile konum ve `deriv(t).normalize()` ile teğet/normal vektör alınarak GPU Vertex/Storage buffer'a yazılır (şekil değişmedikçe **yalnızca bir kez** hesaplanır!).
   - WGSL vertex shader, her karede yalnızca `fft_bins[i]` değerini okuyup ilgili noktadaki normal yönü boyunca çubuğu, noktayı veya şeridi dışa/içe uzatır.
3. **Özel Maske & SDF Glow:**
   - Albüm kapağı veya efekt maskeleri için `kurbo::ParamCurveNearest` ile CPU'da/compute shader'da tek seferlik SDF dokusu pişirilir; tek geçişte pürüzsüz kenar yumuşatma ve ucuz analitik glow uygulanır.

### 6.2. Modüler Widget Şeması (JSON Preset / Layout Sistemi)
Her widget, tek `wgpu` sahne grafiği içinde bağımsız bir düğüm (node) olarak tanımlanır ve tek bir JSON profil dosyasında saklanır:

```json
{
  "profileName": "Cosmic Clarity",
  "monitorId": "DISPLAY1",
  "widgets": [
    {
      "id": "vis-main",
      "type": "visualizer",
      "position": { "x": 0.5, "y": 0.5, "anchor": "center" },
      "size": { "w": 420, "h": 420 },
      "zIndex": 1,
      "style": {
        "shapeMode": "custom_svg_or_radial",
        "shapeSource": "builtin://circle",
        "barCount": 96,
        "barWidth": 4.0,
        "innerRadius": 115.0,
        "sensitivity": 1.35,
        "colorMode": "album_art_palette",
        "glowIntensity": 0.65,
        "centerAlbumArt": { "enabled": true, "mask": "circle", "spinOnPlay": true }
      }
    },
    {
      "id": "lyrics-kinetic",
      "type": "kinetic_lyrics",
      "position": { "x": 0.18, "y": 0.35, "anchor": "center" },
      "size": { "w": 520, "h": 260 },
      "zIndex": 2,
      "style": {
        "preset": "editorial_emphasis",
        "fontFamily": "Montserrat",
        "baseFontSize": 24,
        "emphasisScale": 1.9,
        "animation": "spring_pop",
        "align": "center",
        "glow": true
      }
    },
    {
      "id": "controls-mini",
      "type": "playback_controls",
      "position": { "x": 0.5, "y": 0.82, "anchor": "center" },
      "style": { "showProgressBar": true, "showTimer": true, "theme": "glass_minimal" }
    }
  ]
}
```

### 6.3. Yerleşik Widget Kataloğu (v1 ve Genişletilebilir Eklenti Mimarisi)
1. **Visualizer Widget** (Radyal, Çizgisel, Dalga, Özel SVG/Bezier Yolu, Albüm Kapağı Çekirdeği)
2. **Kinetic Lyrics Widget** (Editoryal vurgu, karaoke kelime parlaması, minimal 2 satır, zaman çizelgesi ofset ayarı)
3. **Playback Controls & Progress Widget** (Play/Pause, Next/Prev, süre sayacı, interaktif/görsel seek bar)
4. **Clock & Track Info Widget** (Ekran görüntüsündeki sol üst saat + minimalist şarkı adı/sanatçı)
5. **Quick Launcher / Status Orb** (Opsiyonel küçük durum göstergesi / tema değiştirici)

---

## 7. Düşük GPU Performans Bütçesi ve Optimizasyon Kuralları

Masaüstü arka planında sürekli çalışacak bir uygulamanın oyunlarda veya dizüstü pil ömründe fark edilmemesi için şu katı kurallar uygulanacaktır:

1. **Tek `wgpu` Device, Monitör Başına Tek Swapchain:** 5 widget için 5 ayrı pencere/GPU context'i yerine tek `wgpu` sahne grafiği.
2. **Akıllı FPS Ölçekleme (Dynamic Frame Pacing):**
   - Müzik çalıyor + ses seviyesi aktif → monitör yenileme hızına kilitli (`PresentMode::AutoVsync`, varsayılan 60 FPS veya kullanıcı seçimi 30/60 FPS).
   - Müzik duraklatıldı veya ses eşik değerinin altında (sessizlik > 2 sn) → **0 FPS (Event-driven uyku)**; sadece saat widget'ı açıksa dakikada/saniyede 1 kez tek kare güncellemesi.
3. **Tam Ekran Uygulama / Oyun Algılama (Auto-Pause):**
   - `GetForegroundWindow()` penceresinin `GetWindowRect()` sınırlarını `GetMonitorInfo()` monitör sınırlarıyla karşılaştırarak hem **Exclusive Fullscreen** hem **Borderless Windowed** oyunları güvenilir şekilde yakala (`SHQueryUserNotificationState` borderless oyunları kaçırabildiği için tek başına kullanılmaz). Tam ekran uygulama aktif monitördeyse render **0 FPS'e duraklatılır** ve FFT analiz döngüsü uyutulur.
4. **Tek Geçişli Analitik SDF Glow (Multi-Pass Blur Yok):**
   - Maliyetli çok geçişli (multi-pass) Gaussian bloom yerine, tek fragment shader içinde mesafe tabanlı üstel/smoothstep parıltı (`analytic SDF glow`) hesaplanır.
5. **CPU → GPU Minimum Veri Transferi:**
   - Her karede GPU'ya yalnızca küçük bir uniform + FFT dizisi (~1–2 KB) gönderilir; şarkı sözü dizilimi ve özel şekil koordinatları yalnızca şarkı/satır/şekil değiştiğinde güncellenir.

---

## 8. Önerilen Proje Klasör Yapısı (Monorepo)

```text
Musicrobo/
├── Cargo.toml                        # Rust workspace
├── crates/
│   ├── musicrobo-core/               # State machine, profil JSON şeması, IPC, ortak tipler
│   ├── musicrobo-platform/           # Win11 24H2 Progman, macOS NSWindow, Linux LayerShell, Fullscreen detektörü
│   ├── musicrobo-audio/              # WASAPI Process Loopback, CoreAudio Tap, PipeWire, RealFFT & Beat DSP
│   ├── musicrobo-media/              # SMTC, MPRIS2, AppleScript köprüleri + Timeline extrapolator
│   ├── musicrobo-lyrics/             # LRCLIB istemcisi, LRC/ELRC/TTML parser, önbellek, opsiyonel CTC hook
│   ├── musicrobo-render/             # wgpu motoru, MSDF metin shaderları, kurbo/usvg custom shape visualizer, widget sahne grafiği
│   └── musicrobo-daemon/             # Arka plan masaüstü servisi (system tray + IPC sunucusu)
├── apps/
│   ├── studio-ui/                    # Tauri v2 + React/TS (Ayarlar, Widget Editör, Bezier/SVG Shape Studio)
│   └── android-wallpaper/            # (Faz 5) Kotlin WallpaperService + JNI -> musicrobo-render
└── docs/
    └── PROJECT_PLAN.md
```

---

## 9. Aşamalı Geliştirme Yol Haritası (Milestones)

### Faz 0: Teknik Doğrulama / PoC (1–2 Hafta)
- [ ] **Win11 24H2 `Progman` PoC:** Rust + `winit` + `wgpu` ile şeffaf pencereyi `Progman` içine `SHELLDLL_DefView` altına ve child `WorkerW` üstüne yerleştirip, kullanıcının mevcut duvar kağıdının görünür kaldığını ve masaüstü simgelerinin üstte olduğunu doğrulamak (`DxgiFromVisual` vs `WS_EX_LAYERED` testi).
- [ ] **WASAPI Process Loopback PoC:** Sadece `Spotify.exe` veya `msedge.exe`/`chrome.exe` sürecinden PCM alıp `realfft` ile 64 bant spektrum çıkarmak.
- [ ] **SMTC Timeline Doğrulaması:** Spotify Desktop ve Chrome YouTube için `LastUpdatedTime` sapmasını ölçmek.

### Faz 1: Çekirdek Render & Modüler Widget Motoru — MVP (3–4 Hafta)
- [ ] Tek `wgpu` bağlamında sahne grafiği + JSON widget profili yükleme/kaydetme.
- [ ] **Edit Mode:** Canvas'ı geçici olarak simgelerin üstüne alıp widget sürükleme, ölçekleme, snap-to-grid ve kilit aç/kapa akışı.
- [ ] **Temel Visualizer Widget:** Radyal spektrum + ortada albüm kapağı + temel renk/palet çıkarma.
- [ ] **Temel Kontrol Widget'ı:** SMTC üzerinden Play/Pause/Next/Prev + ilerleme çubuğu.
- [ ] **Low-GPU Korumaları:** Sessizlikte 0 FPS uyku ve tam ekran oyun algılama (Auto-Pause).

### Faz 2: Kinetik Şarkı Sözü Motoru (3–4 Hafta)
- [ ] `LRCLIB` entegrasyonu (`/api/get`, `/api/search`), yerel SQLite/disk önbelleği, LRC/ELRC/TTML ayrıştırıcı.
- [ ] `cosmic-text` + MSDF glyph atlas pipeline ve WGSL spring/glow shader'ları.
- [ ] Ekran görüntüsündeki gibi **Editoryal Vurgu Planlayıcı** (kelime önemine göre çoklu font boyutu, ağırlık ve staggered kinetik yerleşim).
- [ ] İsteğe bağlı CTC Forced Aligner yan modülü (sadece düz söz bulunan parçalar için).

### Faz 3: Custom Shape Studio & Tauri v2 Kontrol Merkezi (3–4 Hafta)
- [ ] On-demand **Tauri v2 (React/TS)** arayüzü: Sistem tepsisi (Tray) menüsü, Widget Mağazası/Preset yükleyici, renk/font/duyarlılık ayarları.
- [ ] **Shape Studio:** `.svg` içe aktarma + tarayıcı içi interaktif Bezier eğri çizim aracı -> `usvg`/`kurbo` ile canlı önizleme.
- [ ] **Ses Kaynağı Yönetimi:** SMTC aktif oturumunu otomatik takip etme veya ayarlardan belirli uygulama/sistem çıkışı seçme.

### Faz 4: Çapraz Platform Masaüstü Genişlemesi (3–4 Hafta)
- [ ] **Linux:** `pipewire-rs` ses yakalama, `zbus` MPRIS2, `zwlr_layer_shell_v1` (KDE/wlroots) + X11 desteği + GNOME Shell eklenti köprüsü değerlendirmesi.
- [ ] **macOS:** `CGWindowLevelForKey(.desktopIconWindow) - 1`, Core Audio Process Taps (`CATapDescription`), `Spotify.app`/`Music.app` AppleScript + tarayıcı sekmeleri için opsiyonel browser extension köprüsü.

### Faz 5: Android Live Wallpaper (İleri Faz)
- [ ] `musicrobo-render` ve `musicrobo-audio` (Android `Visualizer` API / medya oturumu) çekirdeklerinin Kotlin `WallpaperService.Engine` + `ANativeWindow` + Vulkan `wgpu` üzerine bağlanması.

---

## 10. Bilinen Riskler ve Azaltma Stratejileri

| Risk | Etki | Azaltma Stratejisi |
|---|---|---|
| **Windows 11 güncellemelerinin `Progman`/`WorkerW` yapısını tekrar değiştirmesi** | Katmanlama kırılabilir | Katmanlama modülünü izole trait arkasında tutmak; Lively/Rainmeter desenleriyle fallback (`WS_EX_LAYERED` top-level bottommost mode) bulundurmak. |
| **Spotify Web API / DRM değişiklikleri** | API tabanlı özelliklerin bozulması | Doğrudan Spotify API'ye bağımlı kalmamak; OS Media Session (SMTC/MPRIS2) + WASAPI Process Loopback ile platform-agnostik çalışmak. |
| **macOS 15.4+ `MediaRemote` kısıtı** | Tarayıcıdaki YouTube sekmelerinin metadatası macOS'ta okunamayabilir | macOS'ta `Spotify.app`/`Music.app` için AppleScript + harici tarayıcılar için opsiyonel hafif tarayıcı eklentisi (Native Messaging/WebSocket) sunmak. |
| **GNOME Wayland'ın `wlr-layer-shell` desteklememesi** | GNOME üzerinde simgelerin arkasına yerleşememe | Faz 4'te GNOME için hafif companion extension sağlamak veya XWayland/normal masaüstü pencere fallback'i sunmak. |
