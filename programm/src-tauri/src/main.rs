// Android Rescue - Stufe 2: Android-Geraete per ADB erkennen.
// Stufe 3: "Auswaehlen" mit echten Daten - Bereiche zaehlen, freier Speicher, Zielordner-Dialog.
// Stufe 4: "Retten" - Dateien per adb pull auf den PC kopieren, optional mit SHA-256-Pruefsumme.
// Stufe 5: HTML-Bericht nach der Rettung (write_report).
// Wiederaufnahme: Dateien, die im Ziel schon in der richtigen Groesse liegen, werden uebersprungen.
// Verlauf: abgeschlossene Rettungen als kleine JSON-Datei in %APPDATA%\Android Rescue\history.json.
// Stufe 6: Kontakte/Kalender (VCF, CSV, ICS), SMS/Anrufe (CSV) und App-Liste (CSV) exportieren;
// dazu MTP-Erkennung (Handys ohne USB-Debugging) und der Rettungs-Assistent mit echtem Stand.
// Bildschirmspiegelung: scrcpy liegt in src-tauri\scrcpy\ und wird von open_scrcpy gestartet.
// MTP-Kopie: Dateien auch OHNE USB-Debugging auf den PC holen (Windows-Dateischnittstelle per
// PowerShell/Shell-COM; mtp_copy).
// Stufe 7 (iPhone): ios_status erkennt ein angeschlossenes iPhone und findet die lokalen Backups
// auf diesem PC (iTunes / "Apple Geraete"); ios_copy_backup kopiert ein Backup in den Zielordner.
// Fotos nach Aufnahmedatum: mit bydate landen Fotos/Videos unter JJJJ\JJJJ-MM\... (dest_rel).
// Doppelte Dateien: check_duplicates vergleicht Groesse und SHA-256 mit dem Zielordner (nur lesend).
// Verschluesselung: mit Passwort werden die geretteten Dateien blockweise mit AES-256-GCM
// verschluesselt (Schluessel per Argon2id, Salz im Dateikopf, Endung .arf); beim Zurueckspielen
// werden sie wieder entschluesselt. Ohne das Passwort ist nichts lesbar.
// Die mitgelieferte adb.exe liegt in src-tauri\platform-tools\ (Weitergabe ueber bundle.resources).
// Vom Handy wird NUR gelesen und kopiert (devices, getprop, du/find/stat, sha256sum, pull);
// auf dem Handy wird nichts geaendert oder geloescht.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use argon2::{Algorithm, Argon2, Params, Version};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

/// Was die Shell eines Handys kann. Android bis 5.1 bringt nur "toolbox" mit: kein find,
/// kein stat -c, kein sha256sum. Ab Android 6 (toybox) ist alles da. Einmal je Geraet fragen
/// und merken - so kostet es nur beim ersten Mal einen Aufruf.
#[derive(Clone, Copy)]
struct Tools {
    stat: bool, // stat -c '%s %Y %n' (Dateiliste in einem Aufruf)
    find: bool, // find -type f (Dateiliste, du, Zaehlen)
    sha: bool,  // sha256sum (Pruefsummen, Duplikate)
}

impl Tools {
    /// Kann die schnelle Dateiliste (find + stat) benutzt werden?
    fn fast(&self) -> bool {
        self.stat && self.find
    }
}

fn tools_of(serial: &str) -> Tools {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Tools>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    if let Some(t) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(serial) {
        return *t;
    }
    // Ein Aufruf fragt alles auf einmal. Wichtig: "find" allein reicht nicht - Android 6 hat
    // toybox, aber je nach Version noch kein "-exec". Deshalb wird genau der Befehl getestet,
    // den die schnelle Dateiliste spaeter benutzt. "true" am Ende: der Status soll nicht meckern.
    let probe = "stat -c %s /sdcard >/dev/null 2>&1 && echo STAT; \
                 find /data/local/tmp -type f -exec stat -c %s {} + >/dev/null 2>&1 && echo FIND; \
                 sha256sum /dev/null >/dev/null 2>&1 && echo SHA; true";
    let text = sh(serial, probe).unwrap_or_default();
    let t = Tools {
        stat: text.lines().any(|l| l.trim() == "STAT"),
        find: text.lines().any(|l| l.trim() == "FIND"),
        sha: text.lines().any(|l| l.trim() == "SHA"),
    };
    let mut c = cache.lock().unwrap_or_else(|e| e.into_inner());
    if c.len() >= 32 {
        c.clear();
    }
    c.insert(serial.to_string(), t);
    t
}

/// Ein gefundenes Geraet (Stufe 2).
#[derive(serde::Serialize)]
struct Device {
    serial: String,
    state: String, // device / unauthorized / offline
    model: Option<String>,
    android: Option<String>,
    batt: Option<u32>, // Akkustand in Prozent (None = unbekannt)
    used: u64,         // belegter Datenspeicher in Bytes (0 = unbekannt)
    total: u64,        // gesamter Datenspeicher in Bytes
    sdk: Option<u32>,  // API-Level (z. B. 23); None = unbekannt
    sha: bool,         // Pruefsummen am Handy moeglich (sha256sum, ab Android 6)
}

/// Zahlen je Bereich fuer den Bildschirm "Auswaehlen" (Stufe 3).
/// files/bytes gelten fuer Datei-Bereiche (Fotos, Dokumente, WhatsApp-Medien);
/// count1/count2 fuer Eintraege (Kontakte/Kalender, SMS/Anrufe, Apps).
#[derive(serde::Serialize)]
struct Cat {
    id: String,
    files: u64,
    bytes: u64,
    count1: u64,
    count2: u64,
}

/// Eine Datei, die gerettet (kopiert) werden soll (Stufe 4).
#[derive(serde::Serialize)]
struct FileEntry {
    area: String, // photo / doc / chat
    path: String, // vollstaendiger Pfad auf dem Handy
    size: u64,
    mtime: u64, // Aenderungszeit in Sekunden seit 1970 (0 = unbekannt)
}

/// Ergebnis einer kopierten Datei (Stufe 4).
#[derive(serde::Serialize)]
struct PullResult {
    bytes: u64,
    file: String, // Zielpfad auf dem PC
    checksum_ok: Option<bool>, // None = nicht geprueft
    skipped: bool, // true = lag schon in richtiger Groesse im Ziel, nicht erneut kopiert
}

/// Wie viele Dateien schon im Zielordner liegen (Wiederaufnahme).
#[derive(serde::Serialize)]
struct Existing {
    count: u64,
    bytes: u64,
}

/// Ein Eintrag im Verlauf abgeschlossener Rettungen (Stufe 5).
#[derive(serde::Serialize, serde::Deserialize)]
struct HistoryEntry {
    when: u64,     // Zeitstempel in Millisekunden
    device: String,
    serial: String,
    bytes: u64,
    files: u64,
    skipped: u64,
    errors: u64,
    duration: u64, // Sekunden
    target: String,
    verify: bool,
}

/// Eine Datei vom Handy mit ihrer Groesse (fuer die Wiederaufnahme).
#[derive(serde::Deserialize)]
struct Item {
    path: String,
    size: u64,
    #[serde(default)]
    mtime: u64, // Aenderungszeit in Sekunden seit 1970 (0 = unbekannt)
}

/// Die Handy-Ordner je Datei-Bereich (Stufe 4). Nur diese Bereiche werden kopiert.
fn area_paths(area: &str) -> &'static [&'static str] {
    match area {
        "photo" => &["/sdcard/DCIM", "/sdcard/Pictures", "/sdcard/Movies"],
        "doc" => &["/sdcard/Download", "/sdcard/Documents"],
        "chat" => &[
            "/sdcard/Android/media/com.whatsapp/WhatsApp/Media",
            "/sdcard/WhatsApp/Media",
            "/sdcard/Android/media/com.facebook.orca",
        ],
        _ => &[],
    }
}

/// Findet die mitgelieferte adb.exe: erst neben der Programmdatei, dann im Projektordner (Entwicklung).
fn adb_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("platform-tools").join("adb.exe");
            if p.is_file() {
                return p;
            }
        }
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("platform-tools")
        .join("adb.exe");
    if dev.is_file() {
        return dev;
    }
    PathBuf::from("adb.exe") // Notfall: adb aus dem System
}

/// Fuehrt adb aus (Argumentliste, keine Shell) und liefert die Ausgabe als Text.
fn run_adb(args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(adb_path());
    cmd.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000; // kein schwarzes Konsolenfenster
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("adb liess sich nicht starten: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Fuehrt einen Befehl in der Shell des Handys aus (lesend).
fn sh(serial: &str, cmd: &str) -> Result<String, String> {
    run_adb(&["-s", serial, "shell", cmd])
}

/// Liest Geraete-Eigenschaften ueber ein einziges "getprop" aus.
fn read_props(serial: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if let Ok(text) = run_adb(&["-s", serial, "shell", "getprop"]) {
        for line in text.lines() {
            // Format je Zeile: [ro.product.model]: [Galaxy S23]
            if let Some((key, value)) = line.split_once("]: [") {
                let k = key.trim_start_matches('[').trim().to_string();
                let v = value.trim_end_matches(']').trim().to_string();
                map.insert(k, v);
            }
        }
    }
    map
}

/// Zaehlt Dateien und Bytes in den angegebenen Handy-Ordnern (nur lesend).
/// Ab Android 6 (toybox) mit "du" + "find" in einem Aufruf, vorher per "ls -l".
fn dir_stats(serial: &str, paths: &[&str]) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    if !tools_of(serial).fast() {
        for (_, size, _) in list_via_ls(serial, paths) {
            files += 1;
            bytes += size;
        }
        return (files, bytes);
    }
    let joined = paths.join(" ");
    // Ein Aufruf liefert beide Werte, getrennt durch die Marke "@@".
    let cmd = format!(
        "du -sk {joined} 2>/dev/null || true; echo @@; find {joined} -type f 2>/dev/null"
    );
    if let Ok(text) = sh(serial, &cmd) {
        let mut after = false;
        for line in text.lines() {
            if line.trim() == "@@" {
                after = true;
                continue;
            }
            if after {
                if !line.trim().is_empty() {
                    files += 1; // die Liste zaehlt Rust (wc fehlt auf alten Geraeten)
                }
            } else if let Some(kb) =
                line.split_whitespace().next().and_then(|x| x.parse::<u64>().ok())
            {
                bytes += kb * 1024;
            }
        }
    }
    (files, bytes)
}

/// Zaehlt die Eintraege eines Android-Inhaltsanbieters (z. B. Kontakte, SMS), nur lesend.
fn count_uri(serial: &str, uri: &str) -> u64 {
    // Nur die Spalte _id holen: die Antwort bleibt klein, und grep wird nicht gebraucht
    // (grep fehlt auf alten Geraeten).
    let cmd = format!("content query --uri {uri} --projection _id 2>/dev/null");
    match sh(serial, &cmd) {
        Ok(text) => text.lines().filter(|l| l.trim_start().starts_with("Row:")).count() as u64,
        Err(_) => 0,
    }
}

/// Setzt einen Pfad fuer die Handy-Shell sicher in einfache Anfuehrungszeichen (Stufe 4).
fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Tokens einer Zeile samt ihrer Position - damit Dateinamen mit Leerzeichen heil bleiben.
fn tokens_at(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in line.char_indices() {
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                out.push((s, &line[s..i]));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        out.push((s, &line[s..]));
    }
    out
}

/// Umkehrung von civil_from_days: (Jahr, Monat, Tag) -> Tage seit 1970-01-01.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "2014-05-01" + "12:34" -> Sekunden seit 1970 (Handy-Zeit, als UTC gerechnet).
fn date_time_secs(date: &str, time: &str) -> Option<u64> {
    let b = date.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let t = time.as_bytes();
    if t.len() != 5 || t[2] != b':' {
        return None;
    }
    let y = date.get(..4)?.parse::<i64>().ok()?;
    let mo = date.get(5..7)?.parse::<i64>().ok()?;
    let d = date.get(8..10)?.parse::<i64>().ok()?;
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let h = time.get(..2)?.parse::<u64>().ok()?;
    let mi = time.get(3..5)?.parse::<u64>().ok()?;
    let days = days_from_civil(y, mo, d);
    if days < 0 {
        return None;
    }
    Some(days as u64 * 86_400 + h * 3_600 + mi * 60)
}

/// Eine Zeile von "ls -l" lesen: "-rw-r--r-- root root 1234 2014-05-01 12:34 IMG_1.jpg".
/// Klappt mit toolbox (Android 2-5) und toybox (ab 6) - die Link-Spalte dazwischen macht
/// nichts, weil Groesse und Datum erkannt werden. Liefert (Name, Groesse, mtime).
fn parse_ls_line(line: &str) -> Option<(String, u64, u64)> {
    let line = line.trim_end_matches(['\r', '\n']);
    if !line.starts_with('-') {
        return None; // Ordner (d), Links (l), Geraete usw. gehoeren nicht in die Rettung
    }
    let toks = tokens_at(line);
    for i in 1..toks.len().saturating_sub(2) {
        if let Some(secs) = date_time_secs(toks[i].1, toks[i + 1].1) {
            let size = match toks[i - 1].1.parse::<u64>() {
                Ok(n) => n,
                Err(_) => return None,
            };
            let name = &line[toks[i + 2].0..];
            if name.is_empty() {
                return None;
            }
            return Some((name.to_string(), size, secs));
        }
    }
    None
}

/// Dateiliste fuer Android ohne toybox: ein Aufruf, der sich selbst durch die Ordner haengt
/// und je Ordner "ls -l" ausgibt (toolbox hat kein find). Ausgabe: "@@<Ordner>" + Zeilen.
fn list_via_ls(serial: &str, roots: &[&str]) -> Vec<(String, u64, u64)> {
    let args = roots.iter().map(|r| shq(r)).collect::<Vec<_>>().join(" ");
    // Tiefe begrenzt, damit ein Link-Kreis nicht endlos laeuft.
    let cmd = format!(
        "walk() {{ d=\"$1\"; n=\"$2\"; echo \"@@$d\"; ls -l \"$d\" 2>/dev/null; \
         if [ \"$n\" -lt 12 ]; then for s in \"$d\"/*/; do [ -d \"$s\" ] && walk \"${{s%/}}\" $((n + 1)); done; fi; }}; \
         walk {args} 0; true"
    );
    // Das "true" am Ende ist wichtig: sh() wertet jeden anderen Exitcode als Fehler und
    // wuerde die ganze Ausgabe wegwerfen (der letzte [-d]-Test kann 1 liefern).
    let mut out = Vec::new();
    let Ok(text) = sh(serial, &cmd) else { return out };
    let mut dir: Option<String> = None;
    for line in text.lines() {
        if let Some(d) = line.strip_prefix("@@") {
            dir = Some(d.trim_end().to_string());
            continue;
        }
        let Some(d) = &dir else { continue };
        if let Some((name, size, mtime)) = parse_ls_line(line) {
            out.push((format!("{}/{}", d.trim_end_matches('/'), name), size, mtime));
        }
    }
    out
}

/// Rechnet einen Handy-Pfad in einen relativen Zielpfad um: /sdcard/DCIM/Camera/x.jpg -> DCIM/Camera/x.jpg.
fn to_relative(src: &str) -> String {
    let trimmed = src.trim_start_matches('/');
    trimmed.strip_prefix("sdcard/").unwrap_or(trimmed).to_string()
}

/// Liegt die Datei in einem Foto-/Video-Ordner? (dieselben Ordner wie area_paths("photo")).
fn is_photo_path(src: &str) -> bool {
    ["/sdcard/DCIM/", "/sdcard/Pictures/", "/sdcard/Movies/"]
        .iter()
        .any(|p| src.starts_with(p))
}

/// Relativer Zielpfad einer Datei. Mit "nach Aufnahmedatum" landen Fotos und Videos unter
/// JJJJ/JJJJ-MM/ (z. B. 2024/2024-05/DCIM/Camera/IMG_1.jpg), sonst wie auf dem Handy.
fn dest_rel(src: &str, mtime: u64, bydate: bool) -> String {
    let base = to_relative(src);
    if bydate && mtime > 0 && is_photo_path(src) {
        let (y, m, _) = civil_from_days((mtime / 86_400) as i64);
        return format!("{:04}/{:04}-{:02}/{}", y, y, m, base);
    }
    base
}

/// Nimmt einen beim Zurueckspielen angelegten Datums-Ordner wieder weg:
/// 2024/2024-05/DCIM/Camera/x.jpg -> DCIM/Camera/x.jpg.
fn strip_date_prefix(rel: &str) -> String {
    let parts: Vec<&str> = rel.split('/').collect();
    let is_year = parts[0].len() == 4 && parts[0].chars().all(|c| c.is_ascii_digit());
    let month = parts.get(1).copied().unwrap_or("").as_bytes();
    let is_month = month.len() == 7
        && month[..4].iter().all(|c| c.is_ascii_digit())
        && month[4] == b'-'
        && month[5..].iter().all(|c| c.is_ascii_digit());
    if parts.len() > 2 && is_year && is_month {
        let rest = parts[2..].join("/");
        if !rest.is_empty() {
            return rest;
        }
    }
    rel.to_string()
}

/// SHA-256 einer Datei auf dem PC (Stufe 4).
fn sha256_file(path: &std::path::Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let out = hasher.finalize();
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// SHA-256 einer Datei auf dem Handy (Stufe 4, nur lesend).
fn sha256_device(serial: &str, path: &str) -> Result<String, String> {
    let cmd = format!("sha256sum {} 2>/dev/null", shq(path));
    let text = sh(serial, &cmd)?;
    Ok(text.split_whitespace().next().unwrap_or("").to_lowercase())
}

/// Akkustand und belegter/gesamter Datenspeicher des Handys (nur lesend).
/// Liefert (None, 0, 0), wenn das Geraet nichts dazu sagt.
fn device_extras(serial: &str) -> (Option<u32>, u64, u64) {
    // Ohne grep: die Zeile "level:" direkt suchen - grep fehlt auf alten Geraeten.
    let batt = sh(serial, "dumpsys battery 2>/dev/null")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.trim().strip_prefix("level:")?.trim().parse::<u32>().ok())
        })
        .filter(|v| *v <= 100);
    let mut used = 0u64;
    let mut total = 0u64;
    // df -k /data: Dateisystem, 1K-Bloecke gesamt, belegt, verfuegbar, ...
    if let Ok(t) = sh(serial, "df -k /data 2>/dev/null") {
        for line in t.lines().rev() {
            let p: Vec<&str> = line.split_whitespace().collect();
            if p.len() >= 4 {
                if let (Ok(tot), Ok(u)) = (p[1].parse::<u64>(), p[2].parse::<u64>()) {
                    total = tot * 1024;
                    used = u * 1024;
                    break;
                }
            }
        }
    }
    (batt, used, total)
}

/// Liest die per ADB erreichbaren Android-Geraete (auch fuer den Rettungs-Assistenten).
fn adb_devices() -> Result<Vec<Device>, String> {
    let text = run_adb(&["devices", "-l"])?;
    let mut list = Vec::new();
    for line in text.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(serial) = parts.next() else { continue };
        let state = parts.next().unwrap_or("unknown").to_string();
        // Das Modell steht bei erlaubten Geraeten schon in der Zeile (model:Galaxy_S23).
        let mut model = parts
            .find_map(|p| p.strip_prefix("model:").map(|m| m.replace('_', " ")));
        let mut android = None;
        let mut sdk = None;
        let mut sha = false;
        let mut batt = None;
        let mut used = 0u64;
        let mut total = 0u64;
        if state == "device" {
            let props = read_props(serial);
            model = props.get("ro.product.model").cloned().or(model);
            android = props.get("ro.build.version.release").cloned();
            sdk = props
                .get("ro.build.version.sdk")
                .and_then(|v| v.trim().parse::<u32>().ok());
            sha = tools_of(serial).sha;
            (batt, used, total) = device_extras(serial);
        }
        list.push(Device {
            serial: serial.to_string(),
            state,
            model,
            android,
            batt,
            used,
            total,
            sdk,
            sha,
        });
    }
    Ok(list)
}

/// Tauri-Befehl: listet die per ADB erreichbaren Android-Geraete auf.
#[tauri::command]
fn list_devices() -> Result<Vec<Device>, String> {
    adb_devices()
}

/// Tauri-Befehl: zaehlt fuer jeden Bereich Dateien/Groessen bzw. Eintraege (Stufe 3).
#[tauri::command(async)]
fn scan_categories(serial: String) -> Result<Vec<Cat>, String> {
    let mut list = Vec::new();

    // Fotos & Videos
    let (f, b) = dir_stats(&serial, &["/sdcard/DCIM", "/sdcard/Pictures", "/sdcard/Movies"]);
    list.push(Cat { id: "photo".into(), files: f, bytes: b, count1: 0, count2: 0 });

    // Dokumente & Downloads
    let (f, b) = dir_stats(&serial, &["/sdcard/Download", "/sdcard/Documents"]);
    list.push(Cat { id: "doc".into(), files: f, bytes: b, count1: 0, count2: 0 });

    // WhatsApp & Messenger (Medien)
    let (f, b) = dir_stats(
        &serial,
        &[
            "/sdcard/Android/media/com.whatsapp/WhatsApp/Media",
            "/sdcard/WhatsApp/Media",
            "/sdcard/Android/media/com.facebook.orca",
        ],
    );
    list.push(Cat { id: "chat".into(), files: f, bytes: b, count1: 0, count2: 0 });

    // Kontakte & Kalender
    let contacts = count_uri(&serial, "content://com.android.contacts/contacts");
    let calendars = count_uri(&serial, "content://com.android.calendar/calendars");
    list.push(Cat { id: "cont".into(), files: 0, bytes: 0, count1: contacts, count2: calendars });

    // Nachrichten & Anrufe
    let sms = count_uri(&serial, "content://sms");
    let calls = count_uri(&serial, "content://call_log/calls");
    list.push(Cat { id: "msg".into(), files: 0, bytes: 0, count1: sms, count2: calls });

    // Apps & App-Daten (nur die Anzahl; App-Daten sind gesperrt)
    // wc fehlt auf alten Geraeten - die Paketzeilen zaehlt Rust.
    let apps = match sh(&serial, "pm list packages 2>/dev/null") {
        Ok(t) => t.lines().filter(|l| l.trim_start().starts_with("package:")).count() as u64,
        Err(_) => 0,
    };
    list.push(Cat { id: "apps".into(), files: 0, bytes: 0, count1: apps, count2: 0 });

    Ok(list)
}

/// Tauri-Befehl: freier Speicherplatz eines Ordners in Bytes (Stufe 3).
#[tauri::command(async)]
fn free_space(path: String) -> Result<u64, String> {
    fs4::available_space(&path).map_err(|e| e.to_string())
}

/// Tauri-Befehl: Zielordner per Windows-Dialog waehlen (Stufe 3).
#[tauri::command(async)]
fn pick_folder(title: String) -> Option<String> {
    rfd::FileDialog::new()
        .set_title(&title)
        .pick_folder()
        .map(|p| p.to_string_lossy().to_string())
}

/// Tauri-Befehl: listet alle zu kopierenden Dateien der gewaehlten Bereiche (Stufe 4, nur lesend).
#[tauri::command(async)]
fn list_pull_files(serial: String, areas: Vec<String>) -> Result<Vec<FileEntry>, String> {
    let tools = tools_of(&serial);
    let mut out = Vec::new();
    for area in &areas {
        let paths = area_paths(area);
        if paths.is_empty() {
            continue;
        }
        if !tools.fast() {
            // Altes Android (toolbox): kein find, kein stat - dann eben per "ls -l".
            for (path, size, mtime) in list_via_ls(&serial, paths) {
                out.push(FileEntry { area: area.clone(), path, size, mtime });
            }
            continue;
        }
        let joined = paths.join(" ");
        // Ein Aufruf: je Datei "Groesse Aenderungszeit Pfad" (auch bei Leerzeichen im Namen).
        let cmd = format!("find {joined} -type f -exec stat -c '%s %Y %n' {{}} + 2>/dev/null");
        if let Ok(text) = sh(&serial, &cmd) {
            for line in text.lines() {
                let line = line.trim_end_matches('\r');
                // Groesse und Zeit sind reine Zahlen, danach folgt der Pfad (der darf Leerzeichen haben).
                let mut it = line.splitn(3, ' ');
                let (Some(size), Some(mtime), Some(path)) = (it.next(), it.next(), it.next()) else {
                    continue;
                };
                if let Ok(size) = size.trim().parse::<u64>() {
                    if path.starts_with('/') {
                        out.push(FileEntry {
                            area: area.clone(),
                            path: path.to_string(),
                            size,
                            mtime: mtime.trim().parse::<u64>().unwrap_or(0),
                        });
                    }
                }
            }
        }
    }
    // Sicherheitsnetz: meldet ein Geraet trotz Probe nichts, wird es noch einmal per "ls -l"
    // versucht - lieber langsam retten als ehrlich leer dastehen.
    if out.is_empty() {
        for area in &areas {
            let paths = area_paths(area);
            if paths.is_empty() {
                continue;
            }
            for (path, size, mtime) in list_via_ls(&serial, paths) {
                out.push(FileEntry { area: area.clone(), path, size, mtime });
            }
        }
    }
    Ok(out)
}

/// Tauri-Befehl: zaehlt Dateien, die im Zielordner schon in genau der Handy-Groesse liegen
/// (Wiederaufnahme nach Kabelabbruch oder Programmneustart). Nur lesend.
#[tauri::command(async)]
fn count_existing(target: String, items: Vec<Item>, bydate: bool, enc: bool) -> Existing {
    let mut count = 0u64;
    let mut bytes = 0u64;
    if target.trim().is_empty() {
        return Existing { count, bytes };
    }
    for item in items {
        let rel = dest_rel(&item.path, item.mtime, bydate);
        let dst = if enc {
            PathBuf::from(&target).join(format!("{rel}.arf"))
        } else {
            PathBuf::from(&target).join(rel)
        };
        if let Ok(m) = std::fs::metadata(&dst) {
            let fits = if enc { m.len() == enc_size(item.size) } else { m.len() == item.size };
            if m.is_file() && fits {
                count += 1;
                bytes += item.size;
            }
        }
    }
    Existing { count, bytes }
}

// ---------------------------------------------------------------------------
// Verschluesselung (AES-256-GCM, Schluessel per Argon2id aus dem Passwort)
// ---------------------------------------------------------------------------

const ENC_MAGIC: &[u8; 4] = b"ARF1";
const ENC_CHUNK: usize = 4 * 1024 * 1024; // 4 MiB je Block (grosse Videos bleiben so im Rahmen)
const ENC_HEAD: u64 = 4 + 16 + 8 + 4; // Kennung, Salz, Zufallsteil, Blockgroesse

/// Gemerkte Schluessel: (Passwort, Salz, Schluessel). Argon2id ist absichtlich langsam, deshalb
/// wird pro Passwort/Salz nur einmal gerechnet.
type KeyCache = std::sync::Mutex<Vec<(String, [u8; 16], [u8; 32])>>;
static KEY_CACHE: std::sync::OnceLock<KeyCache> = std::sync::OnceLock::new();

fn key_cache() -> &'static KeyCache {
    KEY_CACHE.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

/// Schluessel aus Passwort und Salz ableiten (Argon2id, 19 MiB, 2 Durchlaeufe).
fn key_with(pass: &str, salt: &[u8; 16]) -> [u8; 32] {
    {
        let cache = key_cache().lock().unwrap_or_else(|e| e.into_inner());
        for (p, s, k) in cache.iter() {
            if p == pass && s == salt {
                return *k;
            }
        }
    }
    let mut key = [0u8; 32];
    if let Ok(params) = Params::new(19_456, 2, 1, Some(32)) {
        let _ = Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into(
            pass.as_bytes(),
            salt,
            &mut key,
        );
    }
    let mut cache = key_cache().lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= 8 {
        cache.remove(0);
    }
    cache.push((pass.to_string(), *salt, key));
    key
}

/// Salz fuer eine neue Rettung: dasselbe wie bisher fuer dieses Passwort, sonst ein neues.
fn salt_for(pass: &str) -> [u8; 16] {
    {
        let cache = key_cache().lock().unwrap_or_else(|e| e.into_inner());
        for (p, s, _) in cache.iter() {
            if p == pass {
                return *s;
            }
        }
    }
    let mut salt = [0u8; 16];
    let _ = getrandom::getrandom(&mut salt);
    salt
}

/// Groesse einer verschluesselten Datei (Kopf + Bloecke mit je 4 Byte Laenge und 16 Byte Pruefsumme).
fn enc_size(plain: u64) -> u64 {
    let chunk = ENC_CHUNK as u64;
    let blocks = if plain == 0 { 1 } else { plain.div_ceil(chunk) };
    ENC_HEAD + plain + blocks * 20
}

/// Verschluesselt eine Datei blockweise nach dst (Endung .arf) und liefert die neue Groesse.
fn encrypt_file(src: &std::path::Path, dst: &std::path::Path, pass: &str) -> Result<u64, String> {
    let salt = salt_for(pass);
    let key = key_with(pass, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;
    let mut prefix = [0u8; 8];
    getrandom::getrandom(&mut prefix).map_err(|e| format!("Zufall fehlt: {e}"))?;

    let input = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mut input = BufReader::new(input);
    let out = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let mut out = BufWriter::new(out);

    let mut head = Vec::with_capacity(ENC_HEAD as usize);
    head.extend_from_slice(ENC_MAGIC);
    head.extend_from_slice(&salt);
    head.extend_from_slice(&prefix);
    head.extend_from_slice(&(ENC_CHUNK as u32).to_le_bytes());
    out.write_all(&head).map_err(|e| e.to_string())?;
    let mut total = head.len() as u64;

    let mut buf = vec![0u8; ENC_CHUNK];
    let mut idx: u32 = 0;
    loop {
        let mut got = 0usize;
        while got < buf.len() {
            match input.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) => return Err(e.to_string()),
            }
        }
        if got == 0 && idx > 0 {
            break; // kein weiterer Block
        }
        let mut nonce = [0u8; 12];
        nonce[..8].copy_from_slice(&prefix);
        nonce[8..].copy_from_slice(&idx.to_le_bytes());
        let ct = cipher
            .encrypt(Nonce::from_slice(&nonce), &buf[..got])
            .map_err(|_| "Verschluesseln fehlgeschlagen".to_string())?;
        out.write_all(&(ct.len() as u32).to_le_bytes()).map_err(|e| e.to_string())?;
        out.write_all(&ct).map_err(|e| e.to_string())?;
        total += 4 + ct.len() as u64;
        idx = idx.wrapping_add(1);
        if got < buf.len() {
            break; // letzter, kleinerer Block
        }
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(total)
}

/// Entschluesselt eine .arf-Datei nach dst und liefert die Groesse der Klardaten.
fn decrypt_file(src: &std::path::Path, dst: &std::path::Path, pass: &str) -> Result<u64, String> {
    let input = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mut input = BufReader::new(input);
    let mut head = [0u8; ENC_HEAD as usize];
    input
        .read_exact(&mut head)
        .map_err(|_| "keine Android-Rescue-Datei".to_string())?;
    if &head[..4] != ENC_MAGIC {
        return Err("keine Android-Rescue-Datei".into());
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&head[4..20]);
    let mut prefix = [0u8; 8];
    prefix.copy_from_slice(&head[20..28]);
    let key = key_with(pass, &salt);
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| e.to_string())?;

    let out = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let mut out = BufWriter::new(out);
    let mut plain = 0u64;
    let mut idx: u32 = 0;
    loop {
        let mut lenb = [0u8; 4];
        let mut got = 0usize;
        while got < 4 {
            match input.read(&mut lenb[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) => return Err(e.to_string()),
            }
        }
        if got == 0 {
            break; // Ende der Datei
        }
        if got < 4 {
            return Err("Datei ist beschaedigt".into());
        }
        let n = u32::from_le_bytes(lenb) as usize;
        if n < 16 || n > ENC_CHUNK + 16 {
            return Err("Datei ist beschaedigt".into());
        }
        let mut ct = vec![0u8; n];
        input
            .read_exact(&mut ct)
            .map_err(|_| "Datei ist beschaedigt".to_string())?;
        let mut nonce = [0u8; 12];
        nonce[..8].copy_from_slice(&prefix);
        nonce[8..].copy_from_slice(&idx.to_le_bytes());
        let pt = cipher
            .decrypt(Nonce::from_slice(&nonce), ct.as_ref())
            .map_err(|_| "Passwort falsch oder Datei beschaedigt".to_string())?;
        out.write_all(&pt).map_err(|e| e.to_string())?;
        plain += pt.len() as u64;
        idx = idx.wrapping_add(1);
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(plain)
}

/// Setzt die Aenderungszeit der Datei auf den Zeitpunkt vom Handy. "adb pull" uebernimmt ihn
/// nicht, sonst traegen alle Sicherungen das Datum des Kopierens.
fn set_mtime(path: &std::path::Path, secs: u64) {
    use std::time::{Duration, UNIX_EPOCH};
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(UNIX_EPOCH + Duration::from_secs(secs));
    }
}

/// Tauri-Befehl: kopiert eine Datei vom Handy (adb pull), optional mit SHA-256-Vergleich (Stufe 4).
/// Liegt die Datei schon in genau dieser Groesse im Ziel, wird sie mit skip_existing uebersprungen.
#[tauri::command(async)]
fn pull_file(
    serial: String,
    src: String,
    target: String,
    size: u64,
    verify: bool,
    skip_existing: bool,
    mtime: u64,
    bydate: bool,
    pass: Option<String>,
) -> Result<PullResult, String> {
    if target.trim().is_empty() {
        return Err("kein Zielordner gewaehlt".into());
    }
    let dst = PathBuf::from(&target).join(dest_rel(&src, mtime, bydate));
    let pass = pass.unwrap_or_default();
    let enc = !pass.trim().is_empty();
    // Verschluesselt bekommt die Datei die Endung .arf; sonst heisst sie wie am Handy.
    let final_path = if enc {
        PathBuf::from(format!("{}.arf", dst.to_string_lossy()))
    } else {
        dst.clone()
    };
    if let Some(parent) = final_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let dst_str = final_path.to_string_lossy().to_string();
    if skip_existing {
        if let Ok(m) = std::fs::metadata(&final_path) {
            let fits = if enc { m.len() == enc_size(size) } else { m.len() == size };
            if m.is_file() && fits {
                if mtime > 0 {
                    set_mtime(&final_path, mtime);
                }
                return Ok(PullResult { bytes: size, file: dst_str, checksum_ok: None, skipped: true });
            }
        }
    }
    // Beim Verschluesseln erst normal holen (so bleibt die Pruefsumme vergleichbar) und dann
    // verschluesseln; die unverschluesselte Zwischendatei wird sofort geloescht.
    let tmp_path = if enc {
        Some(PathBuf::from(format!("{}.download", dst.to_string_lossy())))
    } else {
        None
    };
    let pull_to = tmp_path.clone().unwrap_or_else(|| final_path.clone());
    let pull_str = pull_to.to_string_lossy().to_string();
    run_adb(&["-s", &serial, "pull", &src, &pull_str])?;
    let bytes = std::fs::metadata(&pull_to).map(|m| m.len()).unwrap_or(0);
    let checksum_ok = if verify {
        match (sha256_device(&serial, &src), sha256_file(&pull_to)) {
            (Ok(a), Ok(b)) => Some(a == b),
            _ => None,
        }
    } else {
        None
    };
    if enc {
        encrypt_file(&pull_to, &final_path, pass.trim())?;
        let _ = std::fs::remove_file(&pull_to);
    }
    // Aufnahmedatum vom Handy als Dateizeit setzen (auch wenn die Ordner nach Datum sortiert sind).
    if mtime > 0 {
        set_mtime(&final_path, mtime);
    }
    Ok(PullResult { bytes, file: dst_str, checksum_ok, skipped: false })
}

/// Wie viele Dateien schon mit gleichem Inhalt im Zielordner liegen (Duplikate).
#[derive(serde::Serialize)]
struct Duplicates {
    count: u64,
    bytes: u64,
    paths: Vec<String>, // Pfade auf dem Handy, die nicht noch einmal kopiert werden muessen
    unsupported: bool,  // true = dieses Android kann keine Pruefsummen berechnen
}

/// Tauri-Befehl: sucht Dateien, die schon mit gleichem Inhalt im Zielordner liegen.
/// Verglichen wird erst die Groesse, dann der SHA-256-Wert (nur lesend, auch am Handy).
#[tauri::command(async)]
fn check_duplicates(
    serial: String,
    target: String,
    items: Vec<Item>,
    bydate: bool,
) -> Result<Duplicates, String> {
    let mut count = 0u64;
    let mut bytes = 0u64;
    let mut paths: Vec<String> = Vec::new();
    if target.trim().is_empty() || items.is_empty() {
        return Ok(Duplicates { count, bytes, paths, unsupported: false });
    }
    // Altes Android (toolbox) kennt kein sha256sum: dann ehrlich "nicht moeglich" melden.
    if !tools_of(&serial).sha {
        return Ok(Duplicates { count, bytes, paths, unsupported: true });
    }

    // 1. Was liegt im Zielordner? Nach Groesse einsortiert, damit nur Gleiches verglichen wird.
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut stack = vec![PathBuf::from(&target)];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for ent in rd.flatten() {
            let Ok(kind) = ent.file_type() else { continue };
            if kind.is_dir() {
                stack.push(ent.path());
            } else if kind.is_file() {
                if let Ok(m) = ent.metadata() {
                    if m.len() > 0 {
                        by_size.entry(m.len()).or_default().push(ent.path());
                    }
                }
            }
        }
    }
    if by_size.is_empty() {
        return Ok(Duplicates { count, bytes, paths, unsupported: false });
    }

    // 2. Nur Dateien pruefen, die nicht schon unter ihrem Zielpfad in richtiger Groesse liegen
    //    (die zaehlt count_existing als "vorhanden").
    let mut cand: Vec<&Item> = Vec::new();
    for it in &items {
        if !by_size.contains_key(&it.size) {
            continue;
        }
        let dst = PathBuf::from(&target).join(dest_rel(&it.path, it.mtime, bydate));
        if let Ok(m) = std::fs::metadata(&dst) {
            if m.is_file() && m.len() == it.size {
                continue;
            }
        }
        cand.push(it);
    }
    if cand.is_empty() {
        return Ok(Duplicates { count, bytes, paths, unsupported: false });
    }

    // 3. Die passenden Dateien im Zielordner einmal einlesen (SHA-256 je Groesse).
    let mut local: HashMap<u64, Vec<String>> = HashMap::new();
    for it in &cand {
        if local.contains_key(&it.size) {
            continue;
        }
        let mut hashes = Vec::new();
        for p in by_size.get(&it.size).cloned().unwrap_or_default() {
            if let Ok(h) = sha256_file(&p) {
                hashes.push(h);
            }
        }
        local.insert(it.size, hashes);
    }

    // 4. Die Handy-Dateien in Bloecken hashen (ein Aufruf fuer viele Dateien).
    let mut dev: HashMap<String, String> = HashMap::new();
    for chunk in cand.chunks(40) {
        let joined = chunk
            .iter()
            .map(|i| shq(&i.path))
            .collect::<Vec<_>>()
            .join(" ");
        let cmd = format!("sha256sum {joined} 2>/dev/null || true");
        if let Ok(text) = sh(&serial, &cmd) {
            for line in text.lines() {
                let line = line.trim_end_matches('\r');
                if let Some((h, rest)) = line.split_once(' ') {
                    if h.len() == 64 {
                        dev.insert(rest.trim_start().to_string(), h.to_lowercase());
                    }
                }
            }
        }
    }

    // 5. Gleicher Inhalt schon da? Dann muss die Datei nicht noch einmal kopiert werden.
    for it in &cand {
        let Some(h) = dev.get(&it.path) else { continue };
        if local.get(&it.size).map(|v| v.iter().any(|x| x == h)).unwrap_or(false) {
            count += 1;
            bytes += it.size;
            paths.push(it.path.clone());
        }
    }
    Ok(Duplicates { count, bytes, paths, unsupported: false })
}

/// Eine installierte App mit dem Pfad ihrer APK (APKs mitsichern).
#[derive(serde::Serialize)]
struct Apk {
    pkg: String,
    path: String,
}

/// Ergebnis einer gesicherten APK.
#[derive(serde::Serialize)]
struct ApkResult {
    bytes: u64,
    file: String,
}

/// Tauri-Befehl: listet die installierten Apps mit dem Pfad ihrer APK (nur lesend).
#[tauri::command(async)]
fn list_apks(serial: String) -> Result<Vec<Apk>, String> {
    let text = sh(&serial, "pm list packages -f 2>/dev/null")?;
    let mut out = Vec::new();
    for line in text.lines() {
        // Aufbau: package:/data/app/~~x==/com.app-y==/base.apk=com.app
        let Some(rest) = line.trim().strip_prefix("package:") else { continue };
        let Some((path, pkg)) = rest.rsplit_once('=') else { continue };
        if path.is_empty() || pkg.is_empty() || !path.ends_with(".apk") {
            continue;
        }
        out.push(Apk { pkg: pkg.to_string(), path: path.to_string() });
    }
    Ok(out)
}

/// Tauri-Befehl: holt die APK einer App in den Unterordner APKs des Zielordners (nur lesend).
#[tauri::command(async)]
fn pull_apk(serial: String, path: String, pkg: String, target: String) -> Result<ApkResult, String> {
    if target.trim().is_empty() {
        return Err("kein Zielordner gewaehlt".into());
    }
    if !path.starts_with('/') || !path.ends_with(".apk") {
        return Err("kein APK-Pfad".into());
    }
    let dir = PathBuf::from(&target).join("APKs");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Paketname als Dateiname: nur unbedenkliche Zeichen.
    let safe: String = pkg
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let dst = dir.join(format!("{safe}.apk"));
    let dst_str = dst.to_string_lossy().to_string();
    run_adb(&["-s", &serial, "pull", &path, &dst_str])?;
    let bytes = std::fs::metadata(&dst).map(|m| m.len()).unwrap_or(0);
    Ok(ApkResult { bytes, file: dst_str })
}

/// Eine Datei aus einem Rettungsordner, die zurueck aufs Handy soll.
#[derive(serde::Serialize)]
struct RestoreItem {
    rel: String, // relativer Pfad, immer mit "/"
    size: u64,
}

/// Sammelt alle Dateien unterhalb eines Ordners (relativer Pfad + Groesse).
fn walk_files(root: &std::path::Path) -> Vec<RestoreItem> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            let Ok(kind) = ent.file_type() else { continue };
            if kind.is_dir() {
                stack.push(p);
            } else if kind.is_file() {
                if let Ok(rel) = p.strip_prefix(root) {
                    out.push(RestoreItem {
                        rel: rel.to_string_lossy().replace('\\', "/"),
                        size: ent.metadata().map(|m| m.len()).unwrap_or(0),
                    });
                }
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// Tauri-Befehl: zeigt, was aus einem Rettungsordner zurueck aufs Handy kaeme.
#[tauri::command(async)]
fn list_restore(source: String) -> Result<Vec<RestoreItem>, String> {
    let root = PathBuf::from(&source);
    if !root.is_dir() {
        return Err("Ordner nicht gefunden".into());
    }
    Ok(walk_files(&root))
}

/// Tauri-Befehl: schiebt eine Datei aus dem Rettungsordner zurueck aufs Handy (adb push).
/// Nur relative Pfade ohne ".." - nichts ausserhalb des Rettungsordners.
#[tauri::command(async)]
fn push_file(
    serial: String,
    source: String,
    rel: String,
    pass: Option<String>,
) -> Result<PushResult, String> {
    let clean = rel.replace('\\', "/");
    if clean.is_empty() || clean.starts_with('/') || clean.contains("..") {
        return Err("ungueltiger Pfad".into());
    }
    let src = PathBuf::from(&source).join(&clean);
    if !src.is_file() {
        return Err("Datei nicht gefunden".into());
    }
    // Verschluesselte Dateien (.arf) muessen erst mit dem Passwort entschluesselt werden.
    let enc = clean.to_lowercase().ends_with(".arf");
    let plain = if enc {
        clean[..clean.len() - 4].to_string()
    } else {
        clean.clone()
    };
    let mut tmp: Option<PathBuf> = None;
    let push_src = if enc {
        let pass = pass.unwrap_or_default();
        if pass.trim().is_empty() {
            return Err("Passwort fehlt".into());
        }
        let t = std::env::temp_dir().join(format!(
            "android-rescue-{}-{}.dec",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        ));
        decrypt_file(&src, &t, pass.trim())?;
        tmp = Some(t.clone());
        t
    } else {
        src.clone()
    };
    // Bei "Fotos nach Aufnahmedatum" angelegte Ordner (2024/2024-05/) gehoeren nicht aufs Handy.
    let dst = format!("/sdcard/{}", strip_date_prefix(&plain));
    // Zielordner auf dem Handy anlegen; mkdir -p meckert nicht, wenn er schon da ist.
    if let Some((dir, _)) = dst.rsplit_once('/') {
        let _ = sh(&serial, &format!("mkdir -p {}", shq(dir)));
    }
    let res = run_adb(&["-s", &serial, "push", &push_src.to_string_lossy(), &dst]);
    let bytes = std::fs::metadata(&push_src).map(|m| m.len()).unwrap_or(0);
    if let Some(t) = tmp {
        let _ = std::fs::remove_file(t); // Klardaten nicht auf dem PC liegen lassen
    }
    res?;
    Ok(PushResult { bytes, path: dst })
}

/// Ergebnis eines einzelnen push_file: Groesse und Zielpfad am Handy.
#[derive(serde::Serialize)]
struct PushResult {
    bytes: u64,
    path: String,
}

/// Eine Datei, die am Handy nachgezaehlt werden soll (Pfad + erwartete Groesse).
#[derive(serde::Deserialize)]
struct VerifyItem {
    path: String,
    size: u64,
}

/// Ergebnis der Nachzaehlung nach dem Zurueckspielen.
#[derive(serde::Serialize)]
struct VerifyResult {
    checked: u64,
    ok: u64,
    bad: Vec<String>,
}

/// Tauri-Befehl: zaehlt nach dem Zurueckspielen die Dateigroessen am Handy nach (nur lesend).
#[tauri::command(async)]
fn verify_restore(serial: String, checks: Vec<VerifyItem>) -> Result<VerifyResult, String> {
    let mut ok = 0u64;
    let mut bad: Vec<String> = Vec::new();
    // In Bloecken, damit die Befehlszeile nicht zu lang wird.
    let tools = tools_of(&serial);
    for chunk in checks.chunks(60) {
        let joined = chunk
            .iter()
            .map(|c| shq(&c.path))
            .collect::<Vec<_>>()
            .join(" ");
        // Altes Android: kein stat -c, dann je Datei "ls -l" (der Pfad wird mit ausgegeben).
        let text = if tools.stat {
            sh(&serial, &format!("stat -c '%s %n' {joined} 2>/dev/null"))?
        } else {
            let mut script = String::new();
            for c in chunk {
                script.push_str(&format!(
                    "echo {}; ls -l {} 2>/dev/null; ",
                    shq(&c.path),
                    shq(&c.path)
                ));
            }
            script.push_str("true"); // sonst meckert sh() ueber den Status der letzten Zeile
            sh(&serial, &script)?
        };
        let mut found: HashMap<String, u64> = HashMap::new();
        let mut cur: Option<String> = None;
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            if line.starts_with('/') {
                cur = Some(line.to_string()); // die selbst ausgegebene Zeile vor "ls -l"
                continue;
            }
            if let Some((_, size, _)) = parse_ls_line(line) {
                if let Some(p) = &cur {
                    found.insert(p.clone(), size);
                }
                continue;
            }
            if let Some((size, path)) = line.split_once(' ') {
                if let Ok(n) = size.trim().parse::<u64>() {
                    found.insert(path.trim_start().to_string(), n);
                }
            }
        }
        for c in chunk {
            match found.get(&c.path) {
                Some(n) if *n == c.size => ok += 1,
                _ => {
                    if bad.len() < 20 {
                        bad.push(c.path.clone());
                    }
                }
            }
        }
    }
    Ok(VerifyResult { checked: checks.len() as u64, ok, bad })
}

/// Ergebnis eines Exports (Stufe 6).
#[derive(serde::Serialize)]
struct ExportResult {
    contacts: u64,
    calendars: u64,
    sms: u64,
    calls: u64,
    apps: u64,
    files: Vec<String>,
}

/// Zerlegt eine "content query"-Zeile ("Row: 0 _id=1, display_name=Max") in Felder.
fn parse_content_row(line: &str) -> Vec<(String, String)> {
    let rest = match line.trim().split_once(' ') {
        Some((head, rest)) if head.starts_with("Row") => rest,
        _ => return Vec::new(),
    };
    // Fuehrende Zeilennummer weg: "0 _id=1, ..." -> "_id=1, ..."
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start();
    let mut fields: Vec<(String, String)> = Vec::new();
    for part in rest.split(", ") {
        match part.split_once('=') {
            Some((k, v)) => fields.push((k.trim().to_string(), v.to_string())),
            None => {
                // Komma im Wert (z. B. "Doe, John"): an das vorige Feld anhaengen.
                if let Some(last) = fields.last_mut() {
                    last.1.push_str(", ");
                    last.1.push_str(part);
                }
            }
        }
    }
    fields
}

/// Liest eine content-query als Zeilen (mehrzeilige Werte werden an den letzten Wert gehaengt).
fn query_rows(serial: &str, uri: &str, projection: &str) -> Vec<Vec<(String, String)>> {
    let cmd = format!("content query --uri {uri} --projection {projection} 2>/dev/null");
    let text = match sh(serial, &cmd) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    let mut rows: Vec<Vec<(String, String)>> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("Row:") {
            rows.push(parse_content_row(line));
        } else if !line.trim().is_empty() {
            if let Some(row) = rows.last_mut() {
                if let Some(last) = row.last_mut() {
                    last.1.push('\n');
                    last.1.push_str(line);
                }
            }
        }
    }
    rows
}

/// Ein Feld aus einer Zeile holen (leer, wenn nicht vorhanden).
fn field<'a>(row: &'a [(String, String)], key: &str) -> &'a str {
    row.iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .unwrap_or("")
}

/// Einen Text fuer CSV maskieren.
fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Eine CSV-Zeile (CRLF, damit Excel sie richtig oeffnet).
fn csv_line(cells: &[String]) -> String {
    let mut out = cells.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",");
    out.push_str("\r\n");
    out
}

/// Sonderzeichen fuer vCard und ICS maskieren.
fn text_esc(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
        .replace('\r', "")
}

/// Tage seit 1970-01-01 -> (Jahr, Monat, Tag).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Millisekunden seit 1970 -> "JJJJ-MM-TT HH:MM:SS" (UTC).
fn fmt_time_ms(ms: u64) -> String {
    let secs = ms / 1000;
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        y,
        m,
        d,
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60
    )
}

/// Millisekunden seit 1970 -> "JJJJMMTTHHMMSSZ" fuer ICS.
fn ics_time(ms: u64) -> String {
    let secs = ms / 1000;
    let (y, m, d) = civil_from_days((secs / 86_400) as i64);
    let rem = secs % 86_400;
    format!(
        "{:04}{:02}{:02}T{:02}{:02}{:02}Z",
        y,
        m,
        d,
        rem / 3_600,
        (rem % 3_600) / 60,
        rem % 60
    )
}

/// Richtung einer SMS als Text.
fn sms_dir(t: i64) -> &'static str {
    match t {
        1 => "received",
        2 => "sent",
        3 => "draft",
        4 => "outbox",
        5 => "failed",
        6 => "queued",
        _ => "",
    }
}

/// Art eines Anrufs als Text.
fn call_kind(t: i64) -> &'static str {
    match t {
        1 => "incoming",
        2 => "outgoing",
        3 => "missed",
        4 => "voicemail",
        5 => "rejected",
        6 => "blocked",
        _ => "",
    }
}

/// Tauri-Befehl: exportiert Kontakte/Kalender (VCF, CSV, ICS), SMS/Anrufe (CSV) und die
/// App-Liste (CSV) in den Ordner Export/ unter dem Zielordner (Stufe 6, nur lesend).
#[tauri::command(async)]
fn export_entries(serial: String, target: String, areas: Vec<String>) -> Result<ExportResult, String> {
    if target.trim().is_empty() {
        return Err("kein Zielordner gewaehlt".into());
    }
    let dir = PathBuf::from(&target).join("Export");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut res = ExportResult { contacts: 0, calendars: 0, sms: 0, calls: 0, apps: 0, files: Vec::new() };

    if areas.iter().any(|a| a == "cont") {
        // Namen, Nummern und Adressen aus den Inhaltsanbietern sammeln.
        let mut order: Vec<String> = Vec::new();
        let mut names: HashMap<String, String> = HashMap::new();
        for row in query_rows(&serial, "content://com.android.contacts/contacts", "_id:display_name") {
            let id = field(&row, "_id").to_string();
            if id.is_empty() || names.contains_key(&id) {
                continue;
            }
            order.push(id.clone());
            names.insert(id, field(&row, "display_name").to_string());
        }
        let mut phones: HashMap<String, Vec<String>> = HashMap::new();
        for row in query_rows(&serial, "content://com.android.contacts/data/phones", "contact_id:data1") {
            let id = field(&row, "contact_id").to_string();
            let num = field(&row, "data1").trim().to_string();
            if !id.is_empty() && !num.is_empty() {
                phones.entry(id).or_default().push(num);
            }
        }
        let mut mails: HashMap<String, Vec<String>> = HashMap::new();
        for row in query_rows(&serial, "content://com.android.contacts/data/emails", "contact_id:data1") {
            let id = field(&row, "contact_id").to_string();
            let addr = field(&row, "data1").trim().to_string();
            if !id.is_empty() && !addr.is_empty() {
                mails.entry(id).or_default().push(addr);
            }
        }
        // Kontakte, die nur als Nummer oder Adresse auftauchen, mitnehmen.
        let extra: Vec<String> = phones
            .keys()
            .chain(mails.keys())
            .filter(|id| !names.contains_key(*id))
            .cloned()
            .collect();
        for id in extra {
            names.insert(id.clone(), String::new());
            order.push(id);
        }

        let mut vcf = String::new();
        let mut csv = String::from("name,phone,email\r\n");
        let mut count = 0u64;
        for id in &order {
            let name = names.get(id).cloned().unwrap_or_default();
            let ph = phones.get(id).cloned().unwrap_or_default();
            let ml = mails.get(id).cloned().unwrap_or_default();
            if name.trim().is_empty() && ph.is_empty() && ml.is_empty() {
                continue;
            }
            count += 1;
            let title = if name.trim().is_empty() {
                ph.first().cloned().unwrap_or_default()
            } else {
                name.clone()
            };
            vcf.push_str("BEGIN:VCARD\r\nVERSION:3.0\r\n");
            vcf.push_str(&format!("FN:{}\r\n", text_esc(&title)));
            vcf.push_str(&format!("N:{};;;;\r\n", text_esc(&name)));
            for p in &ph {
                vcf.push_str(&format!("TEL:{}\r\n", text_esc(p)));
            }
            for m in &ml {
                vcf.push_str(&format!("EMAIL:{}\r\n", text_esc(m)));
            }
            vcf.push_str("END:VCARD\r\n");
            csv.push_str(&csv_line(&[
                title,
                ph.first().cloned().unwrap_or_default(),
                ml.first().cloned().unwrap_or_default(),
            ]));
        }
        std::fs::write(dir.join("contacts.vcf"), vcf).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("contacts.csv"), csv).map_err(|e| e.to_string())?;
        res.files.push("Export/contacts.vcf".into());
        res.files.push("Export/contacts.csv".into());
        res.contacts = count;

        // Kalender als ICS.
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let mut ics = String::from(
            "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//xNeophytex//Android Rescue//EN\r\nCALSCALE:GREGORIAN\r\n",
        );
        let mut cal = 0u64;
        for row in query_rows(
            &serial,
            "content://com.android.calendar/events",
            "_id:title:dtstart:dtend:eventLocation",
        ) {
            let id = field(&row, "_id").to_string();
            let start: u64 = field(&row, "dtstart").trim().parse().unwrap_or(0);
            if id.is_empty() || start == 0 {
                continue;
            }
            let title = field(&row, "title").trim().to_string();
            let end: u64 = field(&row, "dtend").trim().parse().unwrap_or(0);
            let loc = field(&row, "eventLocation").trim().to_string();
            cal += 1;
            ics.push_str("BEGIN:VEVENT\r\n");
            ics.push_str(&format!("UID:{id}@android-rescue\r\n"));
            ics.push_str(&format!("DTSTAMP:{}\r\n", ics_time(now_ms)));
            ics.push_str(&format!("DTSTART:{}\r\n", ics_time(start)));
            if end > start {
                ics.push_str(&format!("DTEND:{}\r\n", ics_time(end)));
            }
            ics.push_str(&format!("SUMMARY:{}\r\n", text_esc(&title)));
            if !loc.is_empty() {
                ics.push_str(&format!("LOCATION:{}\r\n", text_esc(&loc)));
            }
            ics.push_str("END:VEVENT\r\n");
        }
        res.calendars = cal;
        if cal > 0 {
            ics.push_str("END:VCALENDAR\r\n");
            std::fs::write(dir.join("calendar.ics"), ics).map_err(|e| e.to_string())?;
            res.files.push("Export/calendar.ics".into());
        }
    }

    if areas.iter().any(|a| a == "msg") {
        // SMS (Zeiten in UTC).
        let mut csv = String::from("address,date_utc,direction,text\r\n");
        let mut n = 0u64;
        for row in query_rows(&serial, "content://sms", "address:date:type:body") {
            let addr = field(&row, "address").trim().to_string();
            let body = field(&row, "body").to_string();
            if addr.is_empty() && body.trim().is_empty() {
                continue;
            }
            let date: u64 = field(&row, "date").trim().parse().unwrap_or(0);
            let kind: i64 = field(&row, "type").trim().parse().unwrap_or(0);
            n += 1;
            csv.push_str(&csv_line(&[addr, fmt_time_ms(date), sms_dir(kind).to_string(), body]));
        }
        std::fs::write(dir.join("sms.csv"), csv).map_err(|e| e.to_string())?;
        res.files.push("Export/sms.csv".into());
        res.sms = n;

        // Anrufe (Zeiten in UTC).
        let mut csv = String::from("number,date_utc,duration_s,type\r\n");
        let mut n = 0u64;
        for row in query_rows(&serial, "content://call_log/calls", "number:date:duration:type") {
            let num = field(&row, "number").trim().to_string();
            let date: u64 = field(&row, "date").trim().parse().unwrap_or(0);
            if num.is_empty() && date == 0 {
                continue;
            }
            let dur: u64 = field(&row, "duration").trim().parse().unwrap_or(0);
            let kind: i64 = field(&row, "type").trim().parse().unwrap_or(0);
            n += 1;
            csv.push_str(&csv_line(&[num, fmt_time_ms(date), dur.to_string(), call_kind(kind).to_string()]));
        }
        std::fs::write(dir.join("calls.csv"), csv).map_err(|e| e.to_string())?;
        res.files.push("Export/calls.csv".into());
        res.calls = n;
    }

    if areas.iter().any(|a| a == "apps") {
        // App-Liste mit Installationspfad (APKs selbst werden nicht kopiert).
        let mut csv = String::from("package,apk\r\n");
        let mut n = 0u64;
        if let Ok(text) = sh(&serial, "pm list packages -f 2>/dev/null") {
            for line in text.lines() {
                let line = line.trim();
                let line = line.strip_prefix("package:").unwrap_or(line);
                if let Some((path, pkg)) = line.rsplit_once('=') {
                    if pkg.trim().is_empty() {
                        continue;
                    }
                    n += 1;
                    csv.push_str(&csv_line(&[pkg.trim().to_string(), path.to_string()]));
                }
            }
        }
        std::fs::write(dir.join("apps.csv"), csv).map_err(|e| e.to_string())?;
        res.files.push("Export/apps.csv".into());
        res.apps = n;
    }

    Ok(res)
}

/// Pfad der Verlaufsdatei: %APPDATA%\Android Rescue\history.json
fn history_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Android Rescue").join("history.json")
}

/// Tauri-Befehl: liest den Verlauf abgeschlossener Rettungen (Stufe 5).
#[tauri::command(async)]
fn load_history() -> Vec<HistoryEntry> {
    std::fs::read_to_string(history_path())
        .ok()
        .and_then(|text| serde_json::from_str::<Vec<HistoryEntry>>(&text).ok())
        .unwrap_or_default()
}

/// Tauri-Befehl: schreibt den Verlauf weg (Stufe 5). Hoechstens 50 Eintraege.
#[tauri::command(async)]
fn save_history(entries: Vec<HistoryEntry>) -> Result<(), String> {
    let path = history_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let list: Vec<&HistoryEntry> = entries.iter().take(50).collect();
    let text = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| e.to_string())
}

/// Tauri-Befehl: schreibt den HTML-Bericht in den Zielordner (Stufe 5).
#[tauri::command(async)]
fn write_report(target: String, name: String, content: String) -> Result<String, String> {
    if target.trim().is_empty() {
        return Err("kein Zielordner gewaehlt".into());
    }
    // Nur einen puren Dateinamen zulassen: nichts ausserhalb des Zielordners schreiben.
    let file = std::path::Path::new(&name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Android-Rescue-Bericht.html")
        .to_string();
    let dst = PathBuf::from(&target).join(file);
    std::fs::write(&dst, content).map_err(|e| e.to_string())?;
    Ok(dst.to_string_lossy().to_string())
}

/// Tauri-Befehl: Zielordner im Windows-Explorer oeffnen (Stufe 4).
#[tauri::command(async)]
fn open_folder(path: String) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err("nur unter Windows".into())
}

/// Fuehrt ein PowerShell-Skript aus (ohne Konsolenfenster) und liefert die Ausgabe.
fn run_powershell(script: &str) -> Result<String, String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000; // kein schwarzes Konsolenfenster
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("PowerShell liess sich nicht starten: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Namen der Handys, die als Dateispeicher (MTP/WPD) am PC haengen - das klappt auch OHNE
/// USB-Debugging. "SWD\\WPDBUSENUM" (Laufwerke, Ordner) wird bewusst ausgefiltert, damit
/// nur richtig angeschlossene Geraete (USB) uebrig bleiben. Nur lesend, keine Geraeteaenderung.
fn mtp_names() -> Vec<String> {
    let script = r#"Get-CimInstance -ClassName Win32_PnPEntity | Where-Object { $_.PNPClass -eq 'WPD' -and $_.PNPDeviceID -like 'USB\*' } | ForEach-Object { $_.Name }"#;
    let mut out: Vec<String> = Vec::new();
    if let Ok(text) = run_powershell(script) {
        for line in text.lines() {
            let name = line.trim();
            if !name.is_empty() && !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Tauri-Befehl: wie heissen die Handys, die nur als Dateispeicher (MTP) angeschlossen sind?
#[tauri::command(async)]
fn mtp_devices() -> Vec<String> {
    mtp_names()
}

/// Display-Zustand eines Handys (nur lesend): "on", "off" oder "unknown".
/// Das klappt nur mit USB-Debugging; ohne Zugriff bleibt es ehrlich "unknown".
fn screen_state(serial: &str) -> String {
    let cmd = "dumpsys power 2>/dev/null | grep -m1 -i wakefulness";
    match sh(serial, cmd) {
        Ok(text) => {
            let low = text.to_lowercase();
            if low.contains("awake") {
                "on".into()
            } else if low.contains("asleep") || low.contains("dozing") || low.contains("dreaming") {
                "off".into()
            } else {
                "unknown".into()
            }
        }
        Err(_) => "unknown".into(),
    }
}

/// Stand fuer den Rettungs-Assistenten (Stufe 6).
#[derive(serde::Serialize)]
struct Status {
    adb_state: String, // device / unauthorized / offline / none
    model: Option<String>,
    screen: String,   // on / off / unknown
    sdk: Option<u32>, // API-Level (None = unbekannt)
    mtp: Vec<String>, // Handys, die nur als Dateispeicher da sind
}

/// Tauri-Befehl: echter Stand fuer den Rettungs-Assistenten (Kabel, Display, USB-Debugging, MTP).
#[tauri::command(async)]
fn assistant_status(serial: Option<String>) -> Status {
    let devices = adb_devices().unwrap_or_default();
    let want = serial.unwrap_or_default();
    let pick = devices
        .iter()
        .find(|d| !want.is_empty() && d.serial == want)
        .or_else(|| devices.iter().find(|d| d.state == "device"))
        .or_else(|| devices.first());
    let (adb_state, model, dev_serial, sdk) = match pick {
        Some(d) => (d.state.clone(), d.model.clone(), d.serial.clone(), d.sdk),
        None => ("none".to_string(), None, String::new(), None),
    };
    let screen = if adb_state == "device" {
        screen_state(&dev_serial)
    } else {
        "unknown".to_string()
    };
    Status { adb_state, model, screen, sdk, mtp: mtp_names() }
}

/// Tauri-Befehl: oeffnet "Dieser PC" im Explorer, damit man das Handy als Dateispeicher sieht.
#[tauri::command(async)]
fn open_explorer_devices() -> Result<(), String> {
    #[cfg(windows)]
    {
        // Der Ordner-GUID ist "Dieser PC" - dort steht das Handy als Laufwerk/Dateispeicher.
        Command::new("explorer.exe")
            .arg("shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}")
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err("nur unter Windows".into())
}

/// Findet den mitgelieferten scrcpy-Ordner: erst neben der Programmdatei, dann im Projekt (Entwicklung).
fn scrcpy_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("scrcpy");
            if p.join("scrcpy.exe").is_file() {
                return Some(p);
            }
        }
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scrcpy");
    if dev.join("scrcpy.exe").is_file() {
        return Some(dev);
    }
    None
}

/// Tauri-Befehl: startet scrcpy - das Handy erscheint in einem eigenen Fenster und laesst sich
/// mit Maus und Tastatur bedienen (hilft bei gesprungenem oder schwarzem Display).
/// Nur Start: auf dem Handy wird nichts geaendert, das Fenster schliesst der Nutzer selbst.
#[tauri::command(async)]
fn open_scrcpy(serial: Option<String>) -> Result<(), String> {
    // scrcpy 5 verlangt Android 5.0 (API 21) oder neuer - vorher ehrlich sagen statt scheitern.
    if let Ok(list) = adb_devices() {
        let want = serial.as_deref().unwrap_or("").trim();
        if let Some(d) = list
            .iter()
            .find(|d| if want.is_empty() { d.state == "device" } else { d.serial == want })
        {
            if let Some(sdk) = d.sdk {
                if sdk < 21 {
                    return Err("Bildschirmspiegelung braucht Android 5 oder neuer".into());
                }
            }
        }
    }
    let dir = scrcpy_dir().ok_or("scrcpy wurde nicht gefunden (Ordner src-tauri/scrcpy fehlt)")?;
    let mut cmd = Command::new(dir.join("scrcpy.exe"));
    cmd.current_dir(&dir);
    // Das mitgelieferte adb benutzen: so laeuft beides mit derselben adb-Version.
    // (scrcpy ab Version 3 kennt kein --adb mehr, sondern liest die Variable ADB.)
    cmd.env("ADB", adb_path());
    if let Some(s) = serial {
        let s = s.trim();
        if !s.is_empty() {
            cmd.args(["-s", s]);
        }
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000; // kein schwarzes Konsolenfenster neben dem Bild
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()
        .map_err(|e| format!("scrcpy liess sich nicht starten: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// MTP: Dateien OHNE USB-Debugging kopieren (Windows-Dateischnittstelle, nur lesen)
// ---------------------------------------------------------------------------

/// Groesse und Anzahl der Dateien in einem Ordner auf dem PC (rekursiv, nur lesend).
fn tree_stats(dir: &std::path::Path) -> (u64, u64) {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for ent in rd.flatten() {
            let Ok(kind) = ent.file_type() else { continue };
            if kind.is_dir() {
                stack.push(ent.path());
            } else if kind.is_file() {
                files += 1;
                bytes += ent.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    (files, bytes)
}

/// Ordner, die per MTP kopiert werden: (Pfad am Handy, Ordnername im Ziel).
/// "Android" waere als ganzer Ordner zu gross, deshalb wird nur der Medien-Ordner von
/// WhatsApp daraus geholt - dort liegen die Bilder und Videos bei neueren Android-Versionen.
fn mtp_areas(areas: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for a in areas {
        let names: &[(&str, &str)] = match a.as_str() {
            "photo" => &[("DCIM", "DCIM"), ("Pictures", "Pictures"), ("Movies", "Movies")],
            "doc" => &[("Download", "Download"), ("Documents", "Documents")],
            "chat" => &[
                ("WhatsApp", "WhatsApp"),
                ("Android/media/com.whatsapp/WhatsApp/Media", "WhatsApp-Media"),
            ],
            _ => &[],
        };
        for (src, dst) in names {
            if !out.iter().any(|(s, _)| s == src) {
                out.push(((*src).to_string(), (*dst).to_string()));
            }
        }
    }
    out
}

/// Text als PowerShell-Argument in einfache Anfuehrungszeichen setzen (nichts wird ausgefuehrt).
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Ergebnis einer MTP-Kopie.
#[derive(serde::Serialize)]
struct MtpResult {
    files: u64,
    bytes: u64,
    folders: Vec<String>,
    missing: Vec<String>,
    target: String,
}

/// Tauri-Befehl: kopiert Fotos/Videos, Dokumente und WhatsApp-Medien ueber die
/// Windows-Dateischnittstelle (MTP) auf den PC - das geht auch ohne USB-Debugging.
/// Vom Handy wird nur gelesen; es wird nichts geaendert oder geloescht.
#[tauri::command(async)]
fn mtp_copy(device: String, target: String, areas: Vec<String>) -> Result<MtpResult, String> {
    if target.trim().is_empty() {
        return Err("kein Zielordner gewaehlt".into());
    }
    let folders = mtp_areas(&areas);
    if folders.is_empty() {
        return Err("keine Bereiche gewaehlt".into());
    }
    std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    // Je Eintrag "Pfad am Handy|Ordnername im Ziel" (Pfade mit "/" werden durchgehangelt).
    let want = folders
        .iter()
        .map(|(src, dst)| ps_quote(&format!("{src}|{dst}")))
        .collect::<Vec<_>>()
        .join(", ");

    // Das Handy im Arbeitsplatz suchen, den internen Speicher oeffnen und die Ordner
    // in den Zielordner kopieren (1552 = ohne Rueckfragen und ohne Fortschrittsfenster).
    let script = format!(
        r#"$ErrorActionPreference = 'Continue'
$name = {dev}
$target = {tgt}
$want = @({want})
try {{
  $sh = New-Object -ComObject Shell.Application
  $pc = $sh.NameSpace(17)
  $dev = $null
  foreach ($it in $pc.Items()) {{ if ($it.Name -eq $name) {{ $dev = $it; break }} }}
  if (-not $dev) {{ foreach ($it in $pc.Items()) {{ if ($it.Name -like "*$name*") {{ $dev = $it; break }} }} }}
  if (-not $dev) {{
    $all = ($pc.Items() | ForEach-Object {{ $_.Name }}) -join ' | '
    Write-Output ("ERR device:" + $all)
    exit 0
  }}
  $store = $null
  foreach ($it in $dev.GetFolder.Items()) {{
    if ($it.IsFolder) {{
      if (-not $store) {{ $store = $it }}
      if ($it.Name -like '*Internal*') {{ $store = $it; break }}
    }}
  }}
  if (-not $store) {{ Write-Output 'ERR storage'; exit 0 }}
  $dst = $sh.NameSpace($target)
  if (-not $dst) {{ Write-Output 'ERR target'; exit 0 }}
  $src = $store.GetFolder
  foreach ($w in $want) {{
    $pair = $w.Split('|', 2)
    $wantPath = $pair[0]
    $wantName = $pair[1]
    $item = $null
    $cur = $src
    $found = $true
    foreach ($part in $wantPath.Split('/')) {{
      $item = $null
      foreach ($it in $cur.Items()) {{ if ($it.Name -eq $part) {{ $item = $it; break }} }}
      if (-not $item) {{ $found = $false; break }}
      $cur = $item.GetFolder
    }}
    if (-not $found) {{ Write-Output ("MISS " + $wantPath); continue }}
    try {{
      $outDir = Join-Path $target $wantName
      [void][System.IO.Directory]::CreateDirectory($outDir)
      $dd = $sh.NameSpace($outDir)
      if (-not $dd) {{ Write-Output ("ERR " + $wantPath + ': Zielordner'); continue }}
      if ($wantPath.Contains('/')) {{
        foreach ($ch in $item.GetFolder.Items()) {{ $dd.CopyHere($ch, 1552) }}
      }} else {{
        $dd.CopyHere($item, 1552)
      }}
      Write-Output ("OK " + $wantPath + '|' + $wantName)
    }} catch {{ Write-Output ("ERR " + $wantPath + ': ' + $_.Exception.Message) }}
  }}
}} catch {{
  Write-Output ("ERR " + $_.Exception.Message)
}}"#,
        dev = ps_quote(&device),
        tgt = ps_quote(&target),
        want = want
    );

    let out = run_powershell(&script)?;
    let mut copied: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<String> = Vec::new();
    let mut errs: Vec<String> = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if let Some(n) = line.strip_prefix("OK ") {
            match n.split_once('|') {
                Some((src, dst)) => copied.push((src.to_string(), dst.to_string())),
                None => copied.push((n.to_string(), n.to_string())),
            }
        } else if let Some(n) = line.strip_prefix("MISS ") {
            missing.push(n.to_string());
        } else if let Some(n) = line.strip_prefix("ERR ") {
            errs.push(n.to_string());
        }
    }
    if copied.is_empty() {
        let detail = if !errs.is_empty() {
            errs.join(" | ")
        } else if !missing.is_empty() {
            format!("auf dem Handy nicht gefunden: {}", missing.join(", "))
        } else {
            out.trim().to_string()
        };
        return Err(if detail.is_empty() {
            "Kein Handy als Dateispeicher gefunden. Am Handy \"Dateiuebertragung\" waehlen.".into()
        } else {
            format!("MTP-Kopie nicht moeglich: {detail}")
        });
    }

    // Die Windows-Kopie laeuft im Hintergrund: warten, bis Dateien und Groesse stehen bleiben.
    let mut last = (0u64, 0u64);
    let mut stable = 0;
    for _ in 0..150 {
        let mut stats = (0u64, 0u64);
        for (_, f) in &copied {
            let (a, b) = tree_stats(&PathBuf::from(&target).join(f));
            stats.0 += a;
            stats.1 += b;
        }
        if stats == last && stats.0 > 0 {
            stable += 1;
            if stable >= 3 {
                break;
            }
        } else {
            stable = 0;
        }
        last = stats;
        std::thread::sleep(std::time::Duration::from_secs(2));
    }

    Ok(MtpResult {
        files: last.0,
        bytes: last.1,
        folders: copied.iter().map(|(src, _)| src.clone()).collect(),
        missing,
        target,
    })
}

// ---------------------------------------------------------------------------
// Stufe 7: iPhone - Erkennung und lokale Backups auf diesem PC
// ---------------------------------------------------------------------------

/// Namen der angeschlossenen Apple-Geraete (iPhone/iPad) per USB-Kennung (05AC = Apple).
fn ios_devices() -> Vec<String> {
    let script = r#"try {
  Get-CimInstance -ClassName Win32_PnPEntity | Where-Object { $_.PNPDeviceID -like 'USB\VID_05AC*' } | ForEach-Object { $_.Name }
} catch { }"#;
    let mut out: Vec<String> = Vec::new();
    if let Ok(text) = run_powershell(script) {
        for line in text.lines() {
            let name = line.trim();
            if name.is_empty() {
                continue;
            }
            let low = name.to_lowercase();
            if !(low.contains("iphone") || low.contains("ipad") || low.contains("apple")) {
                continue;
            }
            if !out.iter().any(|n| n == name) {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// Bekannte Ordner mit iPhone-Backups (iTunes und die App "Apple Geraete").
fn backup_roots() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(up) = std::env::var_os("USERPROFILE") {
        out.push(
            PathBuf::from(&up)
                .join("Apple")
                .join("MobileSync")
                .join("Backup"),
        );
    }
    if let Some(ap) = std::env::var_os("APPDATA") {
        out.push(
            PathBuf::from(&ap)
                .join("Apple Computer")
                .join("MobileSync")
                .join("Backup"),
        );
    }
    out
}

/// Ein lokales iPhone-Backup auf dem PC.
#[derive(serde::Serialize)]
struct IosBackup {
    id: String,
    path: String,
    files: u64,
    bytes: u64,
    when: u64, // Zeitstempel in Millisekunden (Aenderungszeit des Ordners)
}

/// Stand fuer den iPhone-Bildschirm.
#[derive(serde::Serialize)]
struct IosStatus {
    connected: bool,
    devices: Vec<String>,
    backups: Vec<IosBackup>,
    roots: Vec<String>,
}

/// Tauri-Befehl: ist ein iPhone angeschlossen und welche Backups liegen auf diesem PC?
/// Alles nur lesend; ohne Backups bleibt die Liste leer (nichts wird erfunden).
#[tauri::command(async)]
fn ios_status() -> IosStatus {
    let devices = ios_devices();
    let mut backups = Vec::new();
    let mut roots = Vec::new();
    for root in backup_roots() {
        if !root.is_dir() {
            continue;
        }
        roots.push(root.to_string_lossy().to_string());
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for ent in rd.flatten() {
            let Ok(kind) = ent.file_type() else { continue };
            if !kind.is_dir() {
                continue;
            }
            let p = ent.path();
            let (files, bytes) = tree_stats(&p);
            if files == 0 {
                continue;
            }
            let when = ent
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            backups.push(IosBackup {
                id: ent.file_name().to_string_lossy().to_string(),
                path: p.to_string_lossy().to_string(),
                files,
                bytes,
                when,
            });
        }
    }
    backups.sort_by(|a, b| b.when.cmp(&a.when));
    backups.truncate(20);
    IosStatus { connected: !devices.is_empty(), devices, backups, roots }
}

/// Ergebnis einer Kopie auf dem PC.
#[derive(serde::Serialize)]
struct CopyResult {
    files: u64,
    bytes: u64,
    path: String,
}

/// Kopiert einen Ordner auf dem PC (rekursiv). Vorhandene Dateien mit gleicher Groesse
/// werden uebersprungen, damit ein zweiter Lauf nicht alles neu schreibt.
fn copy_tree(src: &std::path::Path, dst: &std::path::Path) -> Result<(u64, u64), String> {
    let mut files = 0u64;
    let mut bytes = 0u64;
    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((s, d)) = stack.pop() {
        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
        let Ok(rd) = std::fs::read_dir(&s) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            let q = d.join(ent.file_name());
            let Ok(kind) = ent.file_type() else { continue };
            if kind.is_dir() {
                stack.push((p, q));
            } else if kind.is_file() {
                let len = ent.metadata().map(|m| m.len()).unwrap_or(0);
                let same = std::fs::metadata(&q)
                    .map(|m| m.is_file() && m.len() == len)
                    .unwrap_or(false);
                if !same {
                    std::fs::copy(&p, &q).map_err(|e| format!("{}: {e}", p.display()))?;
                }
                files += 1;
                bytes += len;
            }
        }
    }
    Ok((files, bytes))
}

/// Tauri-Befehl: kopiert ein lokales iPhone-Backup in den Zielordner (Unterordner
/// iPhone-Backup-<Nummer>). Es werden nur Ordner aus den bekannten Backup-Sammlungen
/// angenommen - nichts anderes auf dem PC.
#[tauri::command(async)]
fn ios_copy_backup(source: String, target: String) -> Result<CopyResult, String> {
    if target.trim().is_empty() {
        return Err("kein Zielordner gewaehlt".into());
    }
    let src = std::fs::canonicalize(&source).map_err(|_| "Backup-Ordner nicht gefunden".to_string())?;
    let inside = backup_roots()
        .iter()
        .filter_map(|r| std::fs::canonicalize(r).ok())
        .any(|r| src.parent().map(|p| p == r).unwrap_or(false));
    if !inside {
        return Err("Dieser Ordner ist kein iPhone-Backup".into());
    }
    let id = src
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "backup".to_string());
    let dst = PathBuf::from(&target).join(format!("iPhone-Backup-{id}"));
    let (files, bytes) = copy_tree(&src, &dst)?;
    Ok(CopyResult { files, bytes, path: dst.to_string_lossy().to_string() })
}

// ---------------------------------------------------------------------------
// iPhone-Backup selbst erstellen (libimobiledevice: idevicebackup2)
// ---------------------------------------------------------------------------

/// Findet den mitgelieferten libimobiledevice-Ordner (idevicebackup2.exe).
fn libimobile_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("libimobile");
            if p.join("idevicebackup2.exe").is_file() {
                return Some(p);
            }
        }
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("libimobile");
    if dev.join("idevicebackup2.exe").is_file() {
        return Some(dev);
    }
    None
}

/// Fuehrt ein Werkzeug aus dem libimobiledevice-Ordner aus (ohne Shell, ohne Fenster).
fn run_imobile(exe: &str, args: &[&str]) -> Result<String, String> {
    let dir = libimobile_dir().ok_or("libimobiledevice wurde nicht gefunden")?;
    let mut cmd = Command::new(dir.join(exe));
    cmd.args(args).current_dir(&dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("{exe} liess sich nicht starten: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Stand der iPhone-Werkzeuge fuer die Oberflaeche (ehrlich: ohne Apple-Dienst geht nichts).
#[derive(serde::Serialize)]
struct IosTools {
    ok: bool,      // Werkzeuge vorhanden
    service: bool, // Apples Geraetedienst erreichbar
    devices: Vec<String>,
    error: Option<String>,
}

/// Tauri-Befehl: sind die Werkzeuge da und erreicht sie das iPhone?
#[tauri::command(async)]
fn ios_tools_status() -> IosTools {
    if libimobile_dir().is_none() {
        return IosTools {
            ok: false,
            service: false,
            devices: Vec::new(),
            error: Some("libimobile fehlt".into()),
        };
    }
    match run_imobile("idevice_id.exe", &["-l"]) {
        Ok(text) => IosTools {
            ok: true,
            service: true,
            devices: text
                .lines()
                .map(|l| l.trim().to_string())
                .filter(|l| !l.is_empty())
                .collect(),
            error: None,
        },
        Err(e) => IosTools { ok: true, service: false, devices: Vec::new(), error: Some(e) },
    }
}

/// Ein laufendes Backup (Prozess + Logdatei).
struct BackupJob {
    child: std::process::Child,
    log: PathBuf,
    dir: String,
}

static BACKUP_JOB: std::sync::OnceLock<std::sync::Mutex<Option<BackupJob>>> =
    std::sync::OnceLock::new();

fn backup_slot() -> &'static std::sync::Mutex<Option<BackupJob>> {
    BACKUP_JOB.get_or_init(|| std::sync::Mutex::new(None))
}

/// Stand eines laufenden iPhone-Backups.
#[derive(serde::Serialize)]
struct BackupState {
    running: bool,
    done: bool,
    pct: u32,
    last: String,
    dir: String,
    error: Option<String>,
}

/// Letzte Prozentzahl aus der Ausgabe von idevicebackup2 (z. B. "Received 1.2 MB (34%)").
fn last_pct(text: &str) -> u32 {
    let mut best = 0u32;
    for part in text.split('%') {
        let digits: String = part.chars().rev().take_while(|c| c.is_ascii_digit()).take(3).collect();
        if digits.is_empty() {
            continue;
        }
        let num: String = digits.chars().rev().collect();
        if let Ok(n) = num.parse::<u32>() {
            if n <= 100 {
                best = n;
            }
        }
    }
    best
}

/// Zeitstempel fuer den Ordnernamen (JJJJ-MM-TT_HHMM, UTC).
fn backup_stamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (y, m, d) = civil_from_days((now / 86_400) as i64);
    let rem = now % 86_400;
    format!("{:04}-{:02}-{:02}_{:02}{:02}", y, m, d, rem / 3600, (rem % 3600) / 60)
}

/// Tauri-Befehl: startet ein vollstaendiges Backup in <Ziel>\iPhone-Backup-<Zeit>.
/// Laeuft im Hintergrund; der Fortschritt kommt ueber ios_backup_state.
#[tauri::command(async)]
fn ios_backup_start(target: String) -> Result<String, String> {
    if target.trim().is_empty() {
        return Err("kein Zielordner gewaehlt".into());
    }
    let dir = libimobile_dir().ok_or("libimobiledevice wurde nicht gefunden")?;
    {
        let mut slot = backup_slot().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = slot.as_mut() {
            if job.child.try_wait().map(|s| s.is_none()).unwrap_or(false) {
                return Err("es laeuft schon ein Backup".into());
            }
        }
        *slot = None;
    }
    // Erst sehen, ob Apples Geraetedienst antwortet und ein iPhone da ist.
    let list = run_imobile("idevice_id.exe", &["-l"]).map_err(|_| {
        "Apple-Geraetedienst nicht erreichbar: iTunes oder die App \"Apple Geraete\" installieren".to_string()
    })?;
    let udid = list
        .lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .ok_or(
            "kein iPhone gefunden: Kabel anschliessen, entsperren und \"Vertrauen\" bestaetigen"
                .to_string(),
        )?
        .to_string();

    let dst = PathBuf::from(&target).join(format!("iPhone-Backup-{}", backup_stamp()));
    std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
    let dst_str = dst.to_string_lossy().to_string();

    // Ausgabe in eine Logdatei: daraus liest die Oberflaeche den Fortschritt.
    let log = std::env::temp_dir().join("android-rescue-ios-backup.log");
    let out = std::fs::File::create(&log).map_err(|e| e.to_string())?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(dir.join("idevicebackup2.exe"));
    cmd.current_dir(&dir)
        .args(["backup", "--full", &dst_str, "-u", &udid])
        .stdin(Stdio::null())
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let child = cmd
        .spawn()
        .map_err(|e| format!("idevicebackup2 liess sich nicht starten: {e}"))?;
    *backup_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(BackupJob {
        child,
        log,
        dir: dst_str.clone(),
    });
    Ok(dst_str)
}

/// Tauri-Befehl: wie weit ist das iPhone-Backup? (wird im Sekundentakt abgefragt)
#[tauri::command(async)]
fn ios_backup_state() -> BackupState {
    let mut slot = backup_slot().lock().unwrap_or_else(|e| e.into_inner());
    let Some(job) = slot.as_mut() else {
        return BackupState {
            running: false,
            done: false,
            pct: 0,
            last: String::new(),
            dir: String::new(),
            error: None,
        };
    };
    let text = std::fs::read_to_string(&job.log).unwrap_or_default();
    let pct = last_pct(&text);
    let raw = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .last()
        .unwrap_or("")
        .trim()
        .to_string();
    let last: String = raw.chars().take(160).collect();
    let status = job.child.try_wait().ok().flatten();
    match status {
        None => BackupState { running: true, done: false, pct, last, dir: job.dir.clone(), error: None },
        Some(s) => {
            let error = if s.success() {
                None
            } else if text.contains("Unable to retrieve device list")
                || text.contains("Could not connect")
                || text.contains("No device found")
            {
                Some(
                    "iPhone nicht erreichbar: Kabel, entsperrtes Display und \"Vertrauen\" pruefen"
                        .to_string(),
                )
            } else if text.trim().is_empty() {
                Some("Backup abgebrochen".to_string())
            } else {
                Some(last.clone())
            };
            let res = BackupState {
                running: false,
                done: s.success(),
                pct: if s.success() { 100 } else { pct },
                last,
                dir: job.dir.clone(),
                error,
            };
            *slot = None;
            res
        }
    }
}

/// Tauri-Befehl: oeffnet Apples iTunes-Downloadseite (fuer den fehlenden Geraetedienst).
#[tauri::command(async)]
fn open_apple_download() -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", "https://support.apple.com/downloads/itunes"]);
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.spawn().map_err(|e| e.to_string())?;
        return Ok(());
    }
    #[allow(unreachable_code)]
    Err("nur unter Windows".into())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            list_devices,
            scan_categories,
            free_space,
            pick_folder,
            list_pull_files,
            count_existing,
            check_duplicates,
            pull_file,
            write_report,
            export_entries,
            load_history,
            save_history,
            open_folder,
            mtp_devices,
            assistant_status,
            open_explorer_devices,
            open_scrcpy,
            mtp_copy,
            ios_status,
            ios_copy_backup,
            list_apks,
            pull_apk,
            list_restore,
            push_file,
            verify_restore,
            ios_tools_status,
            ios_backup_start,
            ios_backup_state,
            open_apple_download
        ])
        .run(tauri::generate_context!())
        .expect("Android Rescue konnte nicht gestartet werden");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ls_zeilen_werden_gelesen() {
        // toolbox (Android 2-5): ohne Link-Spalte
        let a = parse_ls_line("-rw-rw-r-- root sdcard_rw 1234 2014-05-01 12:34 IMG_0001.JPG").unwrap();
        assert_eq!(a.0, "IMG_0001.JPG");
        assert_eq!(a.1, 1234);
        // toybox (ab Android 6): mit Link-Spalte, Leerzeichen im Namen bleiben heil
        let b =
            parse_ls_line("-rw-rw---- 1 u0_a12 sdcard_rw 99 2023-11-04 07:08 mein foto (1).jpg").unwrap();
        assert_eq!(b.0, "mein foto (1).jpg");
        assert_eq!(b.1, 99);
        // Ordner und Links gehoeren nicht in die Rettung
        assert!(parse_ls_line("drwxrwx--- 2 root sdcard_rw 4096 2023-11-04 07:08 Camera").is_none());
        assert!(parse_ls_line("total 48").is_none());
    }

    #[test]
    fn datum_und_tage_passen() {
        assert_eq!(date_time_secs("1970-01-01", "00:00"), Some(0));
        assert_eq!(date_time_secs("2023-11-14", "22:13"), Some(1_700_000_000 - 20));
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        let (y, m, d) = civil_from_days(19_600); // 2023-08-31
        assert_eq!((y, m, d), (2023, 8, 31));
        assert_eq!(days_from_civil(y, m as i64, d as i64), 19_600);
    }
}
