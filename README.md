<p align="center"><img src="logo.png" alt="Android Rescue – System Recovery & Repair Toolkit" width="420"></p>

# Android Rescue

**Sprache wählen / Choose language:** [<kbd>English</kbd>](#english) · [<kbd>Deutsch</kbd>](#deutsch)

## English

Rescues data from phones – Android and iPhone – onto your PC. Everything stays local: no account, no cloud, no internet connection. The phone is only read from and copied; nothing is changed or deleted on it.

- **Version:** 0.1.1
- **Platform:** Windows 10/11 (x64), WebView2
- **Author:** xNeophytex
- **License:** MIT (see [LICENSE](LICENSE))

### Features

- **Connect:** detects Android phones via the bundled ADB (model, Android version, battery, storage). Phones without USB debugging show up as "File access (MTP)".
- **Old and new Androids:** Android Rescue probes once per device what its shell can do and uses the slower `ls` path on Android 2.x–5.x; checksums and duplicate detection are honestly switched off there instead of faked.
- **MTP copy:** pulls photos, videos, documents and WhatsApp media through the Windows file interface – even without USB debugging.
- **iPhone:** detects a connected iPhone, lists local backups and creates a backup itself with the bundled libimobiledevice (iTunes format).
- **Rescue assistant:** real state of cable, display and USB debugging; screen mirroring via bundled scrcpy (Android 5 and newer).
- **Select and rescue:** counts the six areas, checks free disk space and copies with `adb pull` including progress, pause, resume and optional SHA-256 verification.
- **Export:** contacts (VCF/CSV), calendar (ICS), SMS, calls and the app list (CSV) into the `Export` subfolder.
- **Extras:** sort photos by capture date, skip duplicate files, AES-256 encryption with a password, save APKs, push a rescue folder back to a new phone, HTML report, history and log file.

### Requirements

- Windows 10/11 with WebView2 (included in Windows 11)
- USB debugging enabled on the phone, confirmed once
- To build it yourself: Node.js, Rust (rustup), Visual Studio Build Tools with C++

### Development

```bash
cd programm
npm install
npx tauri icon app-icon.png   # once, creates src-tauri/icons
npm run dev
```

### Build

```bash
cd programm
npm run build                  # installers: NSIS setup and MSI in src-tauri/target/release/bundle/
npx tauri build --no-bundle    # executable only (for the portable version)
```

The portable version lives in `programm/portable/`: `Android Rescue.exe` plus `platform-tools/` (ADB), `scrcpy/`, `libimobile/` and `README-Portable.txt`. Copy the folder and start the `.exe` – nothing is installed.

### Project layout

- `programm/` – the app: UI in `src/`, Rust part in `src-tauri/`, check script in `scripts/check.mjs`
- `programm/portable/` – ready-to-run portable version
- `infos/` – project notes and test list (German)
- `LICENSE` – MIT license

### Bundled tools

ADB (platform-tools 37.0.3, Google/Apache-2.0), scrcpy 5.0.1 (Apache-2.0), libimobiledevice 1.4.0 for Windows (LGPL-2.1) and the Inter and Space Grotesk fonts (SIL OFL). License texts ship with the project: `programm/src-tauri/platform-tools/NOTICE.txt`, `programm/src-tauri/scrcpy/LICENSE.txt`, `programm/src-tauri/libimobile/LICENSE-LGPL-2.1.txt` and `programm/src/fonts/LICENSE-*.txt`. Nothing is downloaded at runtime. An overview is in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

### Test status

Syntax, the Rust build, the German/English texts, embedded scripts and logic test runs are checked. Real-device runs, the installed setup and the window itself are not fully tested yet – open points are listed in [`infos/testliste.txt`](infos/testliste.txt) (German).

### License

MIT – see [LICENSE](LICENSE). Copyright 2026 xNeophytex; the name must be credited when redistributed.

---

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20me-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/xneophytex)

## Deutsch

Rettet Daten von Handys – Android und iPhone – auf den PC. Alles bleibt lokal: kein Konto, keine Cloud, keine Internetverbindung. Vom Handy wird nur gelesen und kopiert, nichts geändert oder gelöscht.

- **Version:** 0.1.1
- **Plattform:** Windows 10/11 (x64), WebView2
- **Ersteller:** xNeophytex
- **Lizenz:** MIT (siehe [LICENSE](LICENSE))

### Was es kann

- **Verbinden:** erkennt Android-Handys über das mitgelieferte ADB (Modell, Android-Version, Akkustand, Speicher). Handys ohne USB-Debugging erscheinen als „Dateizugriff (MTP)“.
- **Alte und neue Androids:** Android Rescue fragt je Gerät einmal, was dessen Shell kann, und nimmt auf Android 2.x–5.x den langsamen `ls`-Weg; Prüfsummen und Duplikat-Prüfung werden dort ehrlich abgeschaltet statt vorgetäuscht.
- **MTP kopieren:** holt Fotos, Videos, Dokumente und WhatsApp-Medien über die Windows-Dateischnittstelle – auch ohne USB-Debugging.
- **iPhone:** erkennt ein angeschlossenes iPhone, listet lokale Backups und erstellt mit dem mitgelieferten libimobiledevice selbst ein Backup (iTunes-Format).
- **Rettungs-Assistent:** echter Stand von Kabel, Display und USB-Debugging; Bildschirmspiegelung per mitgeliefertem scrcpy (ab Android 5).
- **Auswählen und Retten:** zählt die sechs Bereiche, prüft den freien Speicherplatz und kopiert per `adb pull` mit Fortschritt, Pause, Wiederaufnahme und optionalem SHA-256-Vergleich.
- **Export:** Kontakte (VCF/CSV), Kalender (ICS), SMS, Anrufe und die App-Liste (CSV) in den Unterordner `Export`.
- **Extras:** Fotos nach Aufnahmedatum ablegen, doppelte Dateien überspringen, AES-256-Verschlüsselung mit Passwort, APKs mitsichern, Rettungsordner aufs neue Handy zurückspielen, HTML-Bericht, Verlauf und Log-Datei.

### Voraussetzungen

- Windows 10/11 mit WebView2 (auf Windows 11 vorhanden)
- USB-Debugging am Handy, einmal bestätigt
- Zum Selbstbauen: Node.js, Rust (rustup), Visual Studio Build Tools mit C++

### Entwickeln

```bash
cd programm
npm install
npx tauri icon app-icon.png   # einmalig, erzeugt src-tauri/icons
npm run dev
```

### Bauen

```bash
cd programm
npm run build                  # Installer: NSIS-Setup und MSI unter src-tauri/target/release/bundle/
npx tauri build --no-bundle    # nur die Exe (für die portable Version)
```

Die portable Version liegt in `programm/portable/`: `Android Rescue.exe` plus `platform-tools/` (ADB), `scrcpy/`, `libimobile/` und `README-Portable.txt`. Ordner kopieren, `.exe` starten – es wird nichts installiert.

### Projektordner

- `programm/` – das Programm: Oberfläche in `src/`, Rust-Teil in `src-tauri/`, Prüfskript in `scripts/check.mjs`
- `programm/portable/` – fertige portable Version
- `infos/` – Projektnotizen und Testliste
- `LICENSE` – MIT-Lizenz

### Mitgelieferte Werkzeuge

ADB (platform-tools 37.0.3, Google/Apache-2.0), scrcpy 5.0.1 (Apache-2.0), libimobiledevice 1.4.0 für Windows (LGPL-2.1) und die Schriften Inter und Space Grotesk (SIL OFL). Die Lizenztexte liegen im Projekt: `programm/src-tauri/platform-tools/NOTICE.txt`, `programm/src-tauri/scrcpy/LICENSE.txt`, `programm/src-tauri/libimobile/LICENSE-LGPL-2.1.txt` und `programm/src/fonts/LICENSE-*.txt`. Zur Laufzeit wird nichts heruntergeladen. Eine Übersicht steht in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

### Teststand

Gebaut und geprüft sind Syntax, Rust-Bau, Texte (Deutsch/Englisch symmetrisch), eingebettete Skripte und Logik-Probeläufe. Mit echtem Handy/iPhone, installiertem Setup und im Fenster ist noch nicht alles getestet – die offenen Punkte stehen in [`infos/testliste.txt`](infos/testliste.txt).

### Lizenz

MIT – siehe [LICENSE](LICENSE). Copyright 2026 xNeophytex; der Name muss bei Weitergabe genannt bleiben.

[![Ko-fi](https://img.shields.io/badge/Ko--fi-Support%20me-FF5E5B?style=for-the-badge&logo=ko-fi&logoColor=white)](https://ko-fi.com/xneophytex)
