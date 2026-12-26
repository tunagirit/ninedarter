<p align="center">
  <img src="docs/afis.png" alt="ninedarter">
</p>

<p align="center">
  <a href="https://tunagirit.github.io/ninedarter/"><img src="https://img.shields.io/badge/▶_Open_the_app-E8590C?style=for-the-badge" alt="▶ Open the app"></a>
  &nbsp;
  <a href="https://github.com/tunagirit/ninedarter/releases/latest"><img src="https://img.shields.io/badge/⬇_Download-111827?style=for-the-badge" alt="⬇ Download"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/WebAssembly-654FF0?style=for-the-badge&logo=webassembly&logoColor=white" alt="WebAssembly">
  <img src="https://img.shields.io/badge/Yew-009A5B?style=for-the-badge" alt="Yew">
  <img src="https://img.shields.io/badge/Tauri-24C8DB?style=for-the-badge&logo=tauri&logoColor=white" alt="Tauri">
  <img src="https://img.shields.io/badge/JavaScript-F7DF1E?style=for-the-badge&logo=javascript&logoColor=black" alt="JavaScript">
  <img src="https://img.shields.io/badge/Java-E76F00?style=for-the-badge&logo=openjdk&logoColor=white" alt="Java">
  <img src="https://img.shields.io/badge/Supabase-1F1F1F?style=for-the-badge&logo=supabase&logoColor=3FCF8E" alt="Supabase">
</p>

<p align="center">
  <a href="https://github.com/tunagirit/ninedarter/releases/latest"><img src="https://img.shields.io/github/v/release/tunagirit/ninedarter?label=version&color=F26B1F" alt="Latest version"></a>
  <img src="https://img.shields.io/badge/Android_%7C_Windows_%7C_macOS_%7C_Linux_%7C_Web-455a64" alt="Android | Windows | macOS | Linux | Web">
  <a href="https://github.com/tunagirit/ninedarter/actions/workflows/test.yml"><img src="https://github.com/tunagirit/ninedarter/actions/workflows/test.yml/badge.svg" alt="Tests"></a>
  <img src="https://img.shields.io/badge/license-All%20rights%20reserved-b71c1c" alt="All rights reserved">
</p>

<p align="center"><a href="#english">English</a> · <a href="#türkçe">Türkçe</a></p>

<p align="center">
  <img src="docs/home.png" width="220" alt="Home">
  <img src="docs/setup.png" width="220" alt="Match setup">
  <img src="docs/x01.png" width="220" alt="X01 match">
</p>

---

<a id="english"></a>

## 🇬🇧 English

### What is it?
**ninedarter** keeps score for your darts nights so you can just throw. Enter a visit total or tap dart by dart; busts, checkouts and impossible scores are handled for you, and every match turns into stats you can actually learn from. Play against friends, an 11-level bot, or train alone.

### 🎯 Games
- **X01** — 301 / 501 / 701 / 1001 or custom · straight, double or master in & out · first-to or best-of · legs and sets · up to 8 players or teams
- **Cricket** — Cricket, Tactics, Fullboard and Akyaka (sequential) · penalty, master, classic points or no-score · teams and round limits
- **Training** — 121 Checkout, Around the Clock, Bob's 27, Doubles Training, Random Checkout, Shanghai

### ✨ Highlights
| | |
|---|---|
| ⌨️ **Fast input** | Quick-score keypad (26, 45, 60, 81, 100, 140, 180) or dart-by-dart, keyboard support, unlimited undo. |
| 🤖 **Bots** | 11 levels, from ~25 to ~107 average, throwing on real board geometry and following checkout routes. |
| 📊 **Stats** | 3-dart average, first 9, checkout %, best leg, high finish, ton counts, cricket MPR, records and trend charts. |
| 👥 **Friends** | Account, profile photo, cloud sync, friends, shared match history, messages and notifications. |
| 🌍 **Online play** | Play X01 or Cricket against anyone in the world: quick match, your own rules, or invite a friend. Both can show their board live while throwing (optional, no sound, nothing is recorded). Lost connection? The match goes on where it was. |
| 📷 **Automatic camera scoring** (beta) | Point your phone at the board: it finds the board, counts your darts and passes the turn when you pull them. The camera picture is processed on the device; for signed-in players the cropped board picture of some darts is sent to improve the detection and can be deleted in the settings. Correcting a dart teaches it, and **Settings → Train the board** lets you throw just to improve the detection. |
| 🗣️ **Caller** | Checkout hints and a recorded referee that calls your scores, in Turkish or English — *“One hundred and eighty!”* |
| 🎨 **Design** | Material 3 Expressive: dynamic colour, expressive shapes, spring motion, light & dark themes. |
| 📴 **Offline** | Install it as an app; it works without internet and without an account. |

### ▶️ Open the app
**https://tunagirit.github.io/ninedarter/**

### 🤖 Android app
**[Download the APK](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter.apk)** (Android 5 or newer; on Android 5 to 9 keep *Android System WebView* and *Chrome* up to date in the Play Store). Android asks once to allow installing from your browser. New versions install from inside the app: *Settings → App update*.

Phone with Android 1.1 to 4.4? There is a separate offline app for it: [ninedarter-legacy](https://github.com/tunagirit/ninedarter-legacy/releases/latest).

### 💻 Windows, macOS and Linux app
| System | Download |
|---|---|
| Windows 10 / 11 | [Setup](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-windows-setup.exe) |
| macOS 12 or newer (Apple and Intel) | [DMG](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-mac.dmg) |
| Linux (64-bit) | [AppImage](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-linux.AppImage) · [deb](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-linux.deb) |

The whole app is written in Rust; this one uses Tauri around the same page. New versions install from inside the app: *Settings → App update* (on Windows, Renstek Launcher does it when it is installed). Every update is signed; a file without the project's signature is refused.

The app is not signed with a paid Microsoft or Apple certificate, so the first start shows a warning. Windows: *More info → Run anyway*. macOS: *System Settings → Privacy & Security → Open Anyway*. On Linux the camera depends on the system's web view, and online matches show single pictures instead of live video.

---

<a id="türkçe"></a>

## 🇹🇷 Türkçe

### Nedir?
**ninedarter**, dart akşamlarında skoru senin yerine tutar, sen sadece at. Toplam skoru gir ya da dart dart dokun; bust, checkout ve imkânsız skorlar otomatik algılanır, her maç gerçekten işine yarayan istatistiklere dönüşür. Arkadaşlarınla, 11 seviyeli botla oyna ya da tek başına antrenman yap.

### 🎯 Oyunlar
- **X01** — 301 / 501 / 701 / 1001 veya özel · straight, double, master giriş ve çıkış · "ilk N" ya da "en iyi N" · leg ve set · 8 oyuncuya kadar ya da takım
- **Cricket** — Cricket, Tactics, Fullboard ve Akyaka (sıralı) · ceza, master, klasik puan ya da cezasız · takım ve tur sınırı
- **Antrenman** — 121 Checkout, Saat Yönünde, Bob's 27, Doubles Training, Rastgele Checkout, Shanghai

### ✨ Öne çıkanlar
| | |
|---|---|
| ⌨️ **Hızlı giriş** | Hızlı skor tuşları (26, 45, 60, 81, 100, 140, 180) ya da dart dart giriş, klavye desteği, sınırsız geri al. |
| 🤖 **Botlar** | 11 seviye, ~25'ten ~107 ortalamaya; gerçek tahta geometrisinde atar, checkout rotalarını izler. |
| 📊 **İstatistik** | 3 dart ortalaması, ilk 9, checkout %, en iyi leg, en yüksek bitiriş, 100+/140+/180, Cricket MPR, rekorlar ve gelişim grafikleri. |
| 👥 **Arkadaşlar** | Hesap, profil fotoğrafı, bulut senkronizasyonu, arkadaşlar, ortak maç geçmişi, mesajlar ve bildirimler. |
| 🌍 **Online oyun** | Dünyanın her yerinden biriyle X01 veya Cricket oyna: hızlı maç, kendi kuralların ya da arkadaşına davet. İkiniz de atarken tahtanızı canlı gösterebilirsiniz (isteğe bağlı, ses yok, kayıt yok). Bağlantı koparsa maç kaldığı yerden sürer. |
| 📷 **Kamerayla otomatik skor** (beta) | Telefonu tahtaya doğrult: tahtayı kendisi bulur, okları sayar, okları çekince sırayı geçirir. Görüntü cihazda işlenir; yanlış okunan oku düzelttikçe öğrenir. |
| 🗣️ **Sesli anons** | Checkout önerileri ve skoru okuyan ses — *“One hundred and eighty!”* |
| 🎨 **Tasarım** | Material 3 Expressive: dinamik renk, ifadeli şekiller, yaylı hareketler, açık ve koyu tema. |
| 📴 **İnternetsiz** | Uygulama olarak yükle; internet ve hesap olmadan da çalışır. |

### ▶️ Uygulamayı aç
**https://tunagirit.github.io/ninedarter/**

### 🤖 Android uygulaması
**[APK'yı indir](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter.apk)** (Android 5 ve üstü; Android 5-9'da Play Store'dan *Android System WebView* ve *Chrome* güncel olmalı). Android, tarayıcından yükleme için bir kez izin ister. Yeni sürümler uygulamanın içinden kurulur: *Ayarlar → Uygulama güncellemesi*.

Telefonun Android 1.1 – 4.4 mü? Onun için ayrı, internetsiz bir uygulama var: [ninedarter-legacy](https://github.com/tunagirit/ninedarter-legacy/releases/latest).

### 💻 Windows, macOS ve Linux uygulaması
| Sistem | İndir |
|---|---|
| Windows 10 / 11 | [Kurulum](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-windows-setup.exe) |
| macOS 12 ve üstü (Apple ve Intel) | [DMG](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-mac.dmg) |
| Linux (64 bit) | [AppImage](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-linux.AppImage) · [deb](https://github.com/tunagirit/ninedarter/releases/latest/download/ninedarter-linux.deb) |

Uygulamanın tamamı Rust ile yazıldı; bilgisayar sürümü aynı sayfayı Tauri ile açar. Yeni sürümler uygulamanın içinden kurulur: *Ayarlar → Uygulama güncellemesi* (Windows'ta Renstek Launcher kuruluysa güncellemeyi o yapar). Her güncelleme imzalıdır; projenin imzasını taşımayan dosya kurulmaz.

Uygulamanın ücretli Microsoft veya Apple sertifikası yok, bu yüzden ilk açılışta uyarı çıkar. Windows: *Ek bilgi → Yine de çalıştır*. macOS: *Sistem Ayarları → Gizlilik ve Güvenlik → Yine de Aç*. Linux'ta kamera, sistemin web görünümüne bağlıdır; online maçlarda canlı görüntü yerine tek tek resimler görünür.

---

<p align="center">
  © 2026 tunagirit · <b>by Renstek</b> · <b>All rights reserved / Tüm hakları saklıdır.</b><br/>
  Contact / İletişim: <a href="https://instagram.com/renstekk">Instagram @renstekk</a> · <a href="mailto:info@renstek.com">info@renstek.com</a><br/>
  The source is public for viewing only — see <a href="LICENSE">LICENSE</a>. · Kaynak kodu yalnızca incelenmek için açıktır — <a href="LICENSE">LICENSE</a>.
</p>
