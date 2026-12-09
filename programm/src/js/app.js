'use strict';
/* Android Rescue - Oberflaeche.
   Echt sind inzwischen: Geraeteerkennung (Verbinden), Bereichszahlen und Zielordner (Auswaehlen)
   sowie das Retten/Kopieren (Retten). Der Fertig-Bildschirm zeigt echte Zahlen; HTML-Bericht und
   Verlauf kommen spaeter. Optik unveraendert wie in css/styles.css. */

const $ = s => document.querySelector(s);
const store = {
  get(k, d) { try { return localStorage.getItem(k) || d; } catch (e) { return d; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch (e) { /* nicht schlimm */ } }
};

// lang/theme: 'system' (automatisch) oder fest gewaehlt
const state = { screen: 'connect', device: 'android', lang: store.get('ar-lang', 'system'), theme: store.get('ar-theme', 'system'), scan: 'idle', devices: [], scanError: null, serial: null, cats: null, catsState: 'idle', catsError: null, catsSerial: null, picked: {}, target: store.get('ar-target', ''), free: null, verify: store.get('ar-verify', '1') === '1', openAfter: store.get('ar-open', '0') === '1', quick: store.get('ar-quick', '0') === '1', report: store.get('ar-report', '1') === '1', apk: store.get('ar-apk', '0') === '1', bydate: store.get('ar-bydate', '0') === '1', dedupe: store.get('ar-dedupe', '0') === '1', onlyNew: store.get('ar-only', '0') === '1', enc: store.get('ar-enc', '0') === '1', pass: '', rsPass: '', logMsg: null, first: store.get('ar-first', '1') === '1', history: [], historyLoaded: false, rescue: null, mtp: [], ast: null, astBusy: false, mtpState: { busy: false, err: null, res: null }, ios: null, iosBusy: false, iosCopy: { busy: false, err: null, res: null }, rs: null, rsSource: '', rsBusy: false, iosTools: null, iosBk: { busy: false, running: false, pct: 0, last: '', dir: '', error: null, done: false } };
const sysDark = matchMedia('(prefers-color-scheme: dark)');
const langNow = () => state.lang !== 'system' ? state.lang : ((navigator.language || 'en').toLowerCase().startsWith('de') ? 'de' : 'en');
const themeNow = () => state.theme !== 'system' ? state.theme : (sysDark.matches ? 'dark' : 'light');
// Aktuelles Handy (fuer die Frage, ob es Pruefsummen berechnen kann).
const deviceNow = () => state.devices.find(d => d.serial === state.serial) || state.devices.find(d => d.state === 'device') || null;
// Alte Androids (bis 5.1) haben kein sha256sum: dann ehrlich ohne Pruefsummen arbeiten.
const shaOk = () => { const d = deviceNow(); return !d || d.sha !== false; };
// Schnellmodus heisst: ohne Pruefsummen-Pruefung kopieren (deutlich schneller).
const verifyOn = () => state.verify && !state.quick && shaOk();
const t = k => I18N[langNow()][k] ?? I18N.en[k] ?? k;

// Symbole
const P = {
  photo: '<rect x="3" y="4" width="18" height="16" rx="3"/><circle cx="9" cy="10" r="1.6"/><path d="M4 18l5-5 4 4 3-3 4 4"/>',
  user: '<circle cx="12" cy="8" r="3.5"/><path d="M5 20c1-4 4-6 7-6s6 2 7 6"/>',
  msg: '<path d="M4 6a2 2 0 012-2h12a2 2 0 012 2v8a2 2 0 01-2 2H10l-5 4v-4H6a2 2 0 01-2-2z"/>',
  chat: '<path d="M12 4a8 8 0 00-6.9 12L4 20l4.1-1.1A8 8 0 1012 4z"/>',
  doc: '<path d="M7 3h7l4 4v14H7z"/><path d="M14 3v4h4"/>',
  apps: '<rect x="4" y="4" width="7" height="7" rx="2"/><rect x="13" y="4" width="7" height="7" rx="2"/><rect x="4" y="13" width="7" height="7" rx="2"/><rect x="13" y="13" width="7" height="7" rx="2"/>',
  warn: '<path d="M12 4l9 16H3z"/><path d="M12 10v4M12 17v.5"/>',
  check: '<path d="M5 12l5 5 9-10"/>'
};
const ic = (n, s = 22) => `<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${P[n]}</svg>`;
const PHONE = '<svg width="116" height="216" viewBox="0 0 116 216" fill="none" aria-hidden="true"><rect x="2" y="2" width="112" height="212" rx="22" style="fill:var(--pf);stroke:var(--bd)" stroke-width="2"/><path d="M70 2l-14 58 22 20-18 36 26 30-10 68M56 60L30 84" style="stroke:var(--bd)" stroke-width="1.5" stroke-linejoin="round"/><circle cx="58" cy="16" r="3" style="fill:var(--at)"/></svg>';

// Bausteine
const btn = (go, key, cls = '') => `<button class="btn ${cls}" data-go="${go}">${t(key)}</button>`;
const head = (title, sub, extra = '') => `<div class="hd"><div><h1>${t(title)}</h1><p class="sub">${t(sub)}</p></div>${extra}</div>`;
const hint = (title, sub, extra = '') => `<section class="card hint">${ic('warn', 26)}<div><b>${t(title)}</b><i>${t(sub)}</i></div>${extra}</section>`;
const ft = (left, right) => `<div class="ft"><span>${left}</span><span class="acts">${right}</span></div>`;

// Kacheln: "&" bleibt beim naechsten Wort, Zusatzzeile bricht nur an den Trennpunkten um
const nb = s => s.replace(' & ', ' &\u00A0');
const meta = s => s.split(' · ').map(p => `<span class="nw">${p}</span>`).join(' · ');

// Zahlen und Groessen je nach Sprache formatieren
const fmtNum = n => n.toLocaleString(langNow() === 'de' ? 'de-DE' : 'en-US');
const fmtBytes = b => {
  const loc = langNow() === 'de' ? 'de-DE' : 'en-US';
  const f = (v, d) => v.toLocaleString(loc, { minimumFractionDigits: d, maximumFractionDigits: d });
  if (b >= 1e9) return f(b / 1e9, 1) + ' GB';
  if (b >= 1e6) return f(b / 1e6, 0) + ' MB';
  if (b >= 1e3) return f(b / 1e3, 0) + ' KB';
  return fmtNum(b) + ' B';
};
// Dauer als "5 Min 12 Sek" bzw. "1 Std 3 Min"
const fmtDuration = s => {
  s = Math.max(0, Math.round(s));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
  if (h > 0) return `${h} ${t('unitHr')} ${m} ${t('unitMin')}`;
  if (m > 0) return `${m} ${t('unitMin')} ${sec} ${t('unitSec')}`;
  return `${sec} ${t('unitSec')}`;
};
// Geschwindigkeit in MB/s
const speedStr = bps => {
  if (!bps || bps <= 0) return '';
  const mb = bps / 1e6;
  const loc = langNow() === 'de' ? 'de-DE' : 'en-US';
  return mb.toLocaleString(loc, { maximumFractionDigits: mb < 10 ? 1 : 0 }) + ' MB/s';
};
const toRel = p => p.replace(/^\/sdcard\//, '');

// Verbindung zum Rust-Teil (nur im Programmfenster vorhanden, nicht im Browser)
const invoke = window.__TAURI__ && window.__TAURI__.core ? window.__TAURI__.core.invoke : null;

// Die iPhone-Erkennung kommt erst in Stufe 7 (Apple: nur lokales Backup). Bis dahin zeigt die
// iPhone-Ansicht ehrlich "noch nicht verfuegbar" statt eines erfundenen Geraets.
const LV_A = [['lvAdb', 'lvAdbD'], ['lvMtp', 'lvMtpD'], ['lvNone', 'lvNoneD']];

// Zugriffsstufen: die aktive (on) bekommt den gruenen Punkt und "Bereit"
const levels = (lv, on) => lv.map(([a, b], i) => `<div class="lv${i === on ? ' on' : ''}"><span class="rd"></span><div><b>${t(a)}</b><i>${t(b)}</i></div>${i === on ? `<span class="chip ok">${t('ready')}</span>` : ''}</div>`).join('');
const devCard = (name, chips, lv) => `<section class="card dev">${PHONE}<div class="di"><div class="tt"><h2>${name}</h2><span class="chip ok">${t('connected')}</span></div><div class="chips">${chips}</div>${lv}</div></section>`;
const warnCard = (title, sub) => `<section class="card hint">${ic('warn', 26)}<div><b>${title}</b><i>${sub}</i></div></section>`;
const infoCard = (title, sub) => `<section class="card"><div class="di"><div class="tt"><h2>${title}</h2></div><p class="sub">${sub}</p></div></section>`;
const scanBtn = () => `<button class="btn b2" data-act="scan">${t('refresh')}</button>`;

// Geraete suchen (Rust-Befehl). Ergebnis steht danach in state.devices.
async function scanDevices() {
  state.scan = 'loading';
  render();
  if (!invoke) { state.scan = 'error'; state.scanError = t('noBridge'); render(); return; }
  try {
    state.devices = (await invoke('list_devices')) || [];
    // Handys ohne USB-Debugging sind oft trotzdem als Dateispeicher (MTP) da.
    try { state.mtp = (await invoke('mtp_devices')) || []; } catch (e) { state.mtp = []; }
    state.scan = 'done';
    state.scanError = null;
  } catch (e) {
    state.devices = [];
    state.mtp = [];
    state.scan = 'error';
    state.scanError = String(e);
  }
  // Nummer des brauchbaren Geraets merken; wechselt sie, werden die Zahlen neu geholt.
  const d0 = state.devices.find(x => x.state === 'device') || state.devices[0];
  const serial = d0 ? d0.serial : null;
  if (serial !== state.serial) { state.cats = null; state.catsState = 'idle'; state.catsSerial = null; }
  state.serial = serial;
  render();
}

// Bereiche vom Handy zaehlen (Rust-Befehl scan_categories).
async function scanCategories() {
  if (!invoke || !state.serial) { state.catsState = 'error'; state.catsError = t('noBridge'); render(); return; }
  state.catsSerial = state.serial;
  state.catsState = 'loading';
  render();
  try {
    const list = (await invoke('scan_categories', { serial: state.serial })) || [];
    state.cats = {};
    list.forEach(c => { state.cats[c.id] = c; });
    state.catsState = 'done';
    state.catsError = null;
  } catch (e) {
    state.catsState = 'error';
    state.catsError = String(e);
  }
  render();
}

// Freien Speicherplatz des Zielordners holen.
async function updateFree() {
  state.free = null;
  if (!invoke || !state.target) return;
  try { state.free = await invoke('free_space', { path: state.target }); } catch (e) { state.free = null; }
}

// Zeitpunkt der letzten fertigen Rettung in denselben Zielordner (0 = keine).
const lastRunFor = target => {
  if (!target) return 0;
  const e = (state.history || []).find(x => x && x.target === target && x.when);
  return e ? e.when : 0;
};

// Zielordner per Windows-Dialog waehlen.
async function pickFolder() {
  if (!invoke) return;
  let p = null;
  try { p = await invoke('pick_folder', { title: t('chooseFolder') }); } catch (e) { p = null; }
  if (p) { state.target = p; store.set('ar-target', p); await updateFree(); }
  render();
}

// Kategorien: [Kennung (wie in Rust), Symbol, Name, standardmaessig ausgewaehlt]
const CATS = [['photo', 'photo', 'cPhoto', 1], ['cont', 'user', 'cCont', 1], ['msg', 'msg', 'cMsg', 1], ['chat', 'chat', 'cChat', 1], ['doc', 'doc', 'cDoc', 1], ['apps', 'apps', 'cApps', 0]];
// Die Auswahl der Kacheln wird gemerkt (ar-areas); ab Werk sind die empfohlenen Bereiche an.
let savedAreas = null;
try { savedAreas = JSON.parse(store.get('ar-areas', '') || 'null'); } catch (e) { savedAreas = null; }
CATS.forEach(([id, , , on]) => { state.picked[id] = savedAreas && typeof savedAreas[id] === 'boolean' ? savedAreas[id] : !!on; });
const CAT_NAME = Object.fromEntries(CATS.map(([id, , name]) => [id, name]));
// "Vorher pruefen": abhakbare Liste, die gespeichert bleibt (ar-check).
const CHECKS = ['ckAuth', 'ckWallet', 'ckSim', 'ckPass', 'ckChat'];
try {
  const rawCheck = JSON.parse(store.get('ar-check', '') || 'null');
  state.checks = CHECKS.map((_, i) => !!(rawCheck && rawCheck[i]));
} catch (e) {
  state.checks = CHECKS.map(() => false);
}
// Bereiche mit Dateien (werden kopiert) und Bereiche mit Eintraegen (Export spaeter, Stufe 6).
const FILE_AREAS = ['photo', 'doc', 'chat'];
const ENTRY_AREAS = ['cont', 'msg', 'apps'];

// Rettung starten: Dateiliste holen, dann Stueck fuer Stueck kopieren (Stufe 4).
async function startRescue() {
  if (!invoke || !state.serial || !state.target) return;
  // Verschluesseln braucht ein Passwort; es wird nirgends gespeichert.
  if (state.enc && state.pass.trim().length < 8) {
    state.rescue = { state: 'error', error: t('encReq'), files: [], totalBytes: 0, areaTotals: {}, areaDone: {}, areaFilesDone: {} };
    state.screen = 'progress';
    render();
    return;
  }
  const areas = FILE_AREAS.filter(a => state.picked[a]);
  const exportAreas = ENTRY_AREAS.filter(a => state.picked[a]);
  if (areas.length === 0 && exportAreas.length === 0) {
    state.rescue = { state: 'error', error: t('noAreaD'), files: [], totalBytes: 0, doneBytes: 0, filesDone: 0, errors: 0, failRun: 0, current: '', elapsed: 0, speed: 0, startedAt: 0, lastPaint: 0, areaTotals: {}, areaDone: {}, areaFilesDone: {}, exportAreas: [] };
    state.screen = 'progress';
    render();
    return;
  }
  const r = state.rescue = {
    state: 'listing', files: [], index: 0, totalBytes: 0, doneBytes: 0, filesDone: 0, errors: 0, failRun: 0,
    current: '', error: null, elapsed: 0, speed: 0, startedAt: 0, lastPaint: 0,
    areaTotals: {}, areaDone: {}, areaFilesDone: {},
    exportAreas, exported: false, exp: null,
    existing: 0, skipped: 0, skippedBytes: 0, skipExisting: true, finished: false, reportPath: null,
    dup: null, dupSkip: false, dupHit: 0
  };
  state.screen = 'progress';
  render();
  try {
    let files = (await invoke('list_pull_files', { serial: state.serial, areas })) || [];
    // "Nur Neues": alles weglassen, was vor der letzten Rettung in denselben Ordner schon gesichert wurde.
    const since = state.onlyNew ? lastRunFor(state.target) : 0;
    if (since) {
      const old = files.filter(f => f.mtime && f.mtime * 1000 <= since);
      files = files.filter(f => !f.mtime || f.mtime * 1000 > since);
      r.oldSkip = { count: old.length, bytes: old.reduce((s, f) => s + f.size, 0) };
      if (!files.length) {
        r.state = 'error';
        r.error = t('onlyNewNone');
        render();
        return;
      }
    }
    // "Wichtiges zuerst": Kamera-Fotos vor allem anderen, damit sie bei einem Abbruch sicher sind.
    if (state.first) {
      const rank = f => {
        const p = f.path.toLowerCase();
        if (p.startsWith('/sdcard/dcim/camera/')) return 0; // Kamera
        if (f.area === 'photo') return 1;                   // uebrige Fotos/Videos
        return 2;                                           // Dokumente, Messenger-Medien
      };
      files.sort((a, b) => rank(a) - rank(b));
    }
    r.files = files;
    files.forEach(f => {
      const tot = r.areaTotals[f.area] || (r.areaTotals[f.area] = { bytes: 0, files: 0 });
      tot.bytes += f.size; tot.files += 1;
      r.areaDone[f.area] = r.areaDone[f.area] || 0;
      r.areaFilesDone[f.area] = r.areaFilesDone[f.area] || 0;
    });
    r.totalBytes = files.reduce((s, f) => s + f.size, 0);
    // Wiederaufnahme: liegen im Ziel schon Dateien in richtiger Groesse, erst fragen.
    const items = files.map(f => ({ path: f.path, size: f.size, mtime: f.mtime || 0 }));
    let ex = { count: 0, bytes: 0 };
    try {
      ex = (await invoke('count_existing', { target: state.target, items, bydate: state.bydate, enc: state.enc })) || ex;
    } catch (e) { /* dann eben ohne Fortsetzen */ }
    // Doppelte Dateien: gleicher Inhalt liegt schon im Zielordner (nur wenn die Einstellung an ist).
    if (state.dedupe && !state.enc && files.length) {
      r.state = 'dupcheck';
      render();
      try {
        const dup = await invoke('check_duplicates', { serial: state.serial, target: state.target, items, bydate: state.bydate });
        r.dup = { count: dup.count || 0, bytes: dup.bytes || 0, set: new Set(dup.paths || []), unsupported: !!dup.unsupported };
      } catch (e) {
        r.dup = { count: 0, bytes: 0, set: null, unsupported: false }; // Vergleich nicht moeglich: dann eben kopieren
      }
      r.state = 'listing';
    }
    if (ex.count > 0 || (r.dup && r.dup.count > 0)) {
      r.existing = ex.count;
      r.skippedBytes = ex.bytes;
      r.state = 'ask';
      render();
      return;
    }
    if (areas.length === 0) {
      // Nur Eintrags-Bereiche gewaehlt: nach dem Export direkt zu "Fertig".
      r.state = 'done';
      await finishRescue();
      state.screen = 'done';
      render();
      return;
    }
    await startCopy(true);
  } catch (e) {
    r.state = 'error';
    r.error = String(e);
    render();
  }
}

// Eintraege exportieren (Kontakte/Kalender, SMS/Anrufe, App-Liste) - Stufe 6.
async function doExport() {
  const r = state.rescue;
  if (!r || !r.exportAreas || !r.exportAreas.length || r.exported) return;
  r.state = 'exporting';
  render();
  try {
    r.exp = await invoke('export_entries', { serial: state.serial, target: state.target, areas: r.exportAreas });
  } catch (e) {
    r.exp = { error: String(e), contacts: 0, calendars: 0, sms: 0, calls: 0, apps: 0, files: [] };
    r.errors = (r.errors || 0) + 1;
  }
  r.exported = true;
  // APKs mitsichern (wenn in den Einstellungen an und der Apps-Bereich gewaehlt ist).
  if (state.apk && r.exportAreas.includes('apps')) await copyApks();
}

// APKs der installierten Apps in den Ordner APKs holen (einzeln, damit der Fortschritt sichtbar ist).
async function copyApks() {
  const r = state.rescue;
  if (!r || !invoke || !state.serial || !state.target) return;
  r.apk = { total: 0, done: 0, files: 0, bytes: 0, err: null };
  try {
    const list = (await invoke('list_apks', { serial: state.serial })) || [];
    r.apk.total = list.length;
    render();
    for (const a of list) {
      if (r.state !== 'exporting') break; // abgebrochen
      try {
        const res = await invoke('pull_apk', { serial: state.serial, path: a.path, pkg: a.pkg, target: state.target });
        r.apk.files += 1;
        r.apk.bytes += res.bytes || 0;
      } catch (e) { /* App gesperrt oder weg: die naechste */ }
      r.apk.done += 1;
      if (r.apk.done % 3 === 0) render();
    }
  } catch (e) {
    r.apk.err = String(e);
  }
  render();
}

// Log-Datei fuer Fehlerberichte: Geraete, Einstellungen und die letzten Fehlermeldungen.
async function exportLog() {
  if (!invoke) return;
  let dir = state.target;
  if (!dir) {
    dir = await invoke('pick_folder', { title: t('chooseFolder') }).catch(() => null);
    if (!dir) return;
  }
  const r = state.rescue || {};
  const dev = state.devices.find(x => x.serial === state.serial);
  const lines = [
    'Android Rescue 0.1.1',
    'Stand: ' + new Date().toISOString(),
    'Sprache/Darstellung: ' + langNow() + ' / ' + themeNow(),
    'System: ' + (navigator.userAgent || '—'),
    'Zielordner: ' + (state.target || '—'),
    'Einstellungen: Pruefsummen ' + (state.verify ? 'an' : 'aus') + ', Schnellmodus ' + (state.quick ? 'an' : 'aus') +
      ', Wichtiges zuerst ' + (state.first ? 'an' : 'aus') + ', Bericht ' + (state.report ? 'an' : 'aus') + ', APKs ' + (state.apk ? 'an' : 'aus') +
      ', nach Datum ' + (state.bydate ? 'an' : 'aus') + ', Duplikate pruefen ' + (state.dedupe ? 'an' : 'aus'),
    'Bereiche: ' + CATS.filter(([id]) => state.picked[id]).map(([, , name]) => name).join(', '),
    'ADB-Geraete: ' + (state.devices.length ? state.devices.map(d => `${d.serial} ${d.state}${d.model ? ' (' + d.model + ')' : ''}`).join('; ') : 'keine'),
    'MTP-Geraete: ' + ((state.mtp || []).join('; ') || 'keine'),
    'iPhone: ' + (!state.ios ? 'nicht abgefragt' : state.ios.connected ? 'erkannt' : 'nicht gefunden'),
    'Letztes Geraet: ' + (dev && dev.model ? dev.model + ' / Android ' + (dev.android || '?') : '—'),
    'Letzte Rettung: ' + (r.state || '—') + ', ' + (r.filesDone || 0) + ' Dateien, ' + (r.errors || 0) + ' Fehler'
  ];
  if (r.error) lines.push('Fehlertext: ' + r.error);
  if (r.exp && r.exp.error) lines.push('Export-Fehler: ' + r.exp.error);
  if (r.apk && r.apk.err) lines.push('APK-Fehler: ' + r.apk.err);
  if (state.mtpState && state.mtpState.err) lines.push('MTP-Fehler: ' + state.mtpState.err);
  if (state.iosCopy && state.iosCopy.err) lines.push('iPhone-Fehler: ' + state.iosCopy.err);
  const d = new Date();
  const stamp = `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}_${pad2(d.getHours())}${pad2(d.getMinutes())}`;
  const name = (langNow() === 'de' ? 'Android-Rescue-Log-' : 'Android-Rescue-log-') + stamp + '.txt';
  try {
    await invoke('write_report', { target: dir, name, content: lines.join('\r\n') + '\r\n' });
    state.logMsg = `${t('logSaved')}: ${name}`;
  } catch (e) {
    state.logMsg = `${t('logFail')}: ${e}`;
  }
  render();
}

// Mit "Wichtiges zuerst" kommen die Eintraege (Kontakte) vor den Dateien.
async function startCopy(skipExisting) {
  if (state.first) await doExport();
  beginCopy(skipExisting);
}

// Kopieren starten. skipExisting: vorhandene Dateien mit gleicher Groesse nicht erneut kopieren.
function beginCopy(skipExisting) {
  const r = state.rescue;
  if (!r) return;
  r.skipExisting = skipExisting;
  // Duplikate werden nur beim Weitermachen uebersprungen; "Neu beginnen" kopiert alles.
  r.dupSkip = !!skipExisting && !!(r.dup && r.dup.set && r.dup.set.size);
  if (!skipExisting) { r.existing = 0; r.skipped = 0; r.skippedBytes = 0; r.dupHit = 0; }
  r.state = 'running';
  r.error = null;
  r.failRun = 0;
  r.startedAt = Date.now();
  r.lastPaint = r.startedAt;
  render();
  loopRescue();
}

// Kopierschleife. Pause/Abbrechen setzen r.state; dann endet die Schleife.
async function loopRescue() {
  const r = state.rescue;
  if (!r || r.state !== 'running') return;
  if (!invoke) { r.state = 'error'; r.error = t('noBridge'); render(); return; }
  while (r.index < r.files.length && r.state === 'running') {
    const f = r.files[r.index];
    r.current = f.path;
    if (r.dupSkip && r.dup && r.dup.set && r.dup.set.has(f.path)) {
      // Gleicher Inhalt liegt schon im Zielordner: nicht noch einmal kopieren.
      r.doneBytes += f.size;
      r.filesDone += 1;
      r.dupHit = (r.dupHit || 0) + 1;
      r.skipped = (r.skipped || 0) + 1;
      r.skippedBytes = (r.skippedBytes || 0) + f.size;
      r.areaDone[f.area] = (r.areaDone[f.area] || 0) + f.size;
      r.areaFilesDone[f.area] = (r.areaFilesDone[f.area] || 0) + 1;
    } else try {
      const res = await invoke('pull_file', { serial: state.serial, src: f.path, target: state.target, size: f.size, verify: verifyOn(), skipExisting: !!r.skipExisting, mtime: f.mtime || 0, bydate: state.bydate, pass: state.enc ? state.pass : null });
      r.doneBytes += res.bytes;
      r.filesDone += 1;
      if (res.skipped) { r.skipped = (r.skipped || 0) + 1; r.skippedBytes = (r.skippedBytes || 0) + res.bytes; }
      r.areaDone[f.area] = (r.areaDone[f.area] || 0) + res.bytes;
      r.areaFilesDone[f.area] = (r.areaFilesDone[f.area] || 0) + 1;
      if (res.checksum_ok === false) r.errors += 1; // Pruefsumme stimmt nicht = Fehler
      r.failRun = 0;
    } catch (e) {
      r.errors += 1;
      r.failRun += 1;
      if (r.failRun >= 3) { r.state = 'paused'; r.error = String(e); break; } // Kabel weg? anhalten
    }
    r.index += 1;
    const now = Date.now();
    r.elapsed = (now - r.startedAt) / 1000;
    r.speed = r.elapsed > 0 ? r.doneBytes / r.elapsed : 0;
    // Restplatz auf dem Ziellaufwerk alle ~2 s frisch nachfragen (reine Anzeige).
    if (now - (r.freeAt || 0) > 2000) {
      r.freeAt = now;
      try { r.freeNow = await invoke('free_space', { path: state.target }); } catch (e) { /* dann eben ohne */ }
    }
    if (now - r.lastPaint > 120) { r.lastPaint = now; render(); }
  }
  if (r.state === 'running') {
    r.elapsed = (Date.now() - r.startedAt) / 1000;
    r.state = 'done';
    await finishRescue();
  }
  render();
}

// Wiederherstellen: Dateien aus einem Rettungsordner zurueck aufs Handy.
async function loadRestore() {
  state.rsBusy = true;
  state.rs = { items: [], busy: false, done: 0, bytes: 0, errors: 0, err: null, finished: false, pushed: [], verify: null };
  if (invoke && state.rsSource) {
    try {
      state.rs.items = (await invoke('list_restore', { source: state.rsSource })) || [];
    } catch (e) {
      state.rs.err = String(e);
    }
  }
  state.rsBusy = false;
  if (state.screen === 'restore') render();
}
async function pickRestore() {
  if (!invoke) return;
  const p = await invoke('pick_folder', { title: t('rsSrc') }).catch(() => null);
  if (!p) return;
  state.rsSource = p;
  await loadRestore();
  render();
}
async function startRestore() {
  const r = state.rs;
  if (!invoke || !r || r.busy || !state.serial || !state.rsSource || !r.items.length) return;
  r.busy = true;
  r.done = 0;
  r.bytes = 0;
  r.errors = 0;
  r.err = null;
  r.finished = false;
  r.pushed = [];
  r.verify = null;
  render();
  for (const it of r.items) {
    if (!r.busy) break;
    try {
      const res = await invoke('push_file', { serial: state.serial, source: state.rsSource, rel: it.rel, pass: state.rsPass || null });
      r.bytes += res.bytes || 0;
      r.pushed.push({ path: res.path, size: res.bytes || 0 });
    } catch (e) {
      r.errors += 1;
    }
    r.done += 1;
    if (r.done % 5 === 0) render();
  }
  r.busy = false;
  r.finished = true;
  render();
  // Am Handy nachzaehlen: stimmen die Groessen der zurueckgespielten Dateien?
  if (r.pushed.length && invoke) {
    try { r.verify = await invoke('verify_restore', { serial: state.serial, checks: r.pushed }); }
    catch (e) { r.verify = { error: String(e) }; }
    render();
  }
}

// Bericht (Stufe 5): HTML-Datei mit den echten Zahlen im Zielordner.
const pad2 = n => String(n).padStart(2, '0');
const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const reportName = () => {
  const d = new Date();
  const stamp = `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}_${pad2(d.getHours())}${pad2(d.getMinutes())}`;
  return (langNow() === 'de' ? 'Android-Rescue-Bericht-' : 'Android-Rescue-report-') + stamp + '.html';
};
const reportBase = p => p.split(/[\\/]/).pop();
const reportHtml = () => {
  const r = state.rescue;
  const dev = state.devices.find(x => x.serial === state.serial);
  const devName = (dev && dev.model ? dev.model : t('unknownDev')) + (dev && dev.android ? ` (Android ${dev.android})` : '');
  const rows = [
    [t('rpDate'), new Date().toLocaleString(langNow() === 'de' ? 'de-DE' : 'en-US')],
    [t('rpDevice'), devName],
    [t('serialNo'), state.serial || '—'],
    [t('rpTarget'), state.target],
    [t('rpBytes'), fmtBytes(r.doneBytes || 0)],
    [t('rpFiles'), fmtNum(r.filesDone || 0)],
    [t('rpSkipped'), r.skipped ? `${fmtNum(r.skipped)} · ${fmtBytes(r.skippedBytes || 0)}` : '0'],
    [t('rpDur'), fmtDuration(r.elapsed || 0)],
    [t('rpErrors'), String(r.errors || 0)],
    [t('rpChecks'), verifyOn() ? t('rpChecksOn') : t('rpChecksOff')],
    ...(state.enc ? [[t('encOn'), t('encEnd')]] : []),
    ...(r.oldSkip && r.oldSkip.count ? [[t('onlyNewSkipped'), `${fmtNum(r.oldSkip.count)} · ${fmtBytes(r.oldSkip.bytes)}`]] : [])
  ];
  const areas = FILE_AREAS.filter(a => r.areaTotals[a]).map(a => [t(CAT_NAME[a]), `${fmtBytes(r.areaDone[a] || 0)} · ${fmtNum(r.areaFilesDone[a] || 0)} ${t('filesUnit')}`]);
  const e = r.exp || {};
  const expSummary = [[t('contactsUnit'), e.contacts], [t('calUnit'), e.calendars], [t('smsUnit'), e.sms], [t('callsUnit'), e.calls], [t('appsUnit'), e.apps]]
    .filter(([, n]) => n > 0).map(([l, n]) => `${fmtNum(n)} ${l}`).join(' · ');
  if (expSummary) rows.push([t('expTitle'), expSummary]);
  const table = list => `<table>${list.map(([k, v]) => `<tr><td>${esc(k)}</td><td>${esc(v)}</td></tr>`).join('')}</table>`;
  return `<!DOCTYPE html>
<html lang="${langNow()}"><head><meta charset="utf-8"><title>${esc(t('rpTitle'))}</title>
<style>
body{font:15px/1.55 "Segoe UI",system-ui,sans-serif;background:#f4f6f9;color:#111827;margin:0;padding:40px}
.wrap{max-width:720px;margin:0 auto}h1{font-size:26px;letter-spacing:-.02em;margin:0 0 4px}
p.s{color:#5b6575;margin:0 0 24px}h2{font-size:17px;margin:28px 0 10px}
table{width:100%;border-collapse:collapse;background:#fff;border-radius:14px;overflow:hidden}
td{padding:12px 16px;border-bottom:1px solid #e6eaf0;vertical-align:top}
td:first-child{color:#5b6575;width:38%}tr:last-child td{border-bottom:0}
small{color:#5b6575;display:block;margin-top:24px}
</style></head><body><div class="wrap">
<h1>${esc(t('rpTitle'))}</h1><p class="s">${esc(t('rpSub'))}</p>
${table(rows)}
<h2>${esc(t('rpAreas'))}</h2>
${table(areas)}
<small>${esc(t('rpNote'))}</small>
</div></body></html>`;
};
async function saveReport() {
  if (!invoke || !state.target || !state.rescue) return null;
  try { return await invoke('write_report', { target: state.target, name: reportName(), content: reportHtml() }); } catch (e) { return null; }
}

// Verlauf: abgeschlossene Rettungen als JSON (hoechstens 50, neueste oben).
async function loadHistory() {
  state.historyLoaded = true;
  if (!invoke) return;
  try { state.history = (await invoke('load_history')) || []; } catch (e) { state.history = []; }
}
async function addHistory(entry) {
  if (!state.historyLoaded) await loadHistory();
  state.history = [entry, ...state.history].slice(0, 50);
  if (invoke) {
    try { await invoke('save_history', { entries: state.history }); } catch (e) { /* Verlauf bleibt zumindest im Speicher */ }
  }
}

// Nach dem Kopieren: Bericht schreiben (wenn an) und Zielordner oeffnen (wenn an).
async function finishRescue() {
  const r = state.rescue;
  if (!r || r.state !== 'done' || r.finished) return;
  r.finished = true;
  if (!r.exported) { await doExport(); r.state = 'done'; }
  if (state.report) r.reportPath = await saveReport();
  const dev = state.devices.find(x => x.serial === state.serial);
  await addHistory({
    when: Date.now(),
    device: (dev && dev.model) || '',
    serial: state.serial || '',
    bytes: r.doneBytes || 0,
    files: r.filesDone || 0,
    skipped: r.skipped || 0,
    errors: r.errors || 0,
    duration: Math.round(r.elapsed || 0),
    target: state.target || '',
    verify: verifyOn()
  });
  if (state.openAfter && invoke && state.target) {
    try { await invoke('open_folder', { path: state.target }); } catch (e) { /* Ordner bleibt zu */ }
  }
}

// Gesamtgroesse der ausgewaehlten Bereiche (nur Bereiche mit Groesse).
const totalBytes = () => CATS.reduce((s, [id]) => s + (state.picked[id] && state.cats && state.cats[id] ? (state.cats[id].bytes || 0) : 0), 0);

// Zusatzzeile einer Kachel aus den echten Zahlen bauen.
const catMeta = c => {
  if (!c) return t('catUnknown');
  switch (c.id) {
    case 'photo': return `${fmtNum(c.files)} ${t('filesUnit')} · ${fmtBytes(c.bytes)}`;
    case 'doc': return `${fmtBytes(c.bytes)} · ${fmtNum(c.files)} ${t('filesUnit')}`;
    case 'chat': return `${fmtBytes(c.bytes)} ${t('mediaUnit')}`;
    case 'cont': return `${fmtNum(c.count1)} ${t('contactsUnit')} · ${fmtNum(c.count2)} ${t('calUnit')}`;
    case 'msg': return `${fmtNum(c.count1)} ${t('smsUnit')} · ${fmtNum(c.count2)} ${t('callsUnit')}`;
    case 'apps': return `${fmtNum(c.count1)} ${t('appsUnit')} · ${t('appsLimited')}`;
  }
  return '';
};
const STEPS = [['connect', 'stConnect'], ['select', 'stSelect'], ['progress', 'stRescue'], ['done', 'stDone']];
const STEP_OF = { connect: 0, assistant: 0, select: 1, progress: 2, done: 3, settings: -1, history: -1, about: -1, guides: -1, restore: -1 };

// Bildschirme
const connectSw = () => `<div class="sg"><button class="seg${state.device === 'android' ? ' on' : ''}" data-dev="android">Android</button><button class="seg${state.device === 'ios' ? ' on' : ''}" data-dev="ios">iPhone</button></div>`;

// Karte fuer die MTP-Kopie (nur wenn ein Handy ohne USB-Debugging am PC haengt).
const mtpCopyCard = () => {
  const s = state.mtpState || {};
  const ok = s.res
    ? `<p class="sub">${t('mtpCopyOk')}: ${fmtNum(s.res.files)} ${t('filesUnit')} · ${fmtBytes(s.res.bytes)}</p>` +
      (s.res.missing && s.res.missing.length ? `<p class="mono">${t('mtpMissing')} ${esc(s.res.missing.join(', '))}</p>` : '')
    : `<p class="sub">${t('mtpCopyD')}</p>`;
  const err = s.err ? `<p class="sub">${esc(t('mtpCopyErr'))}: ${esc(s.err)}</p>` : '';
  const acts = s.busy
    ? `<button class="btn b2 sm" data-act="mtpCopy">${t('mtpCopyBusy')}</button>`
    : `<button class="btn b2 sm" data-act="mtpCopy">${t('mtpCopyBtn')}</button>` +
      (s.res ? `<button class="btn b2 sm" data-act="open">${t('openFolder')}</button>` : '');
  return `<section class="card"><div class="di"><div class="tt"><h2>${t('mtpCopyT')}</h2></div>${ok}${err}<div class="chips">${acts}</div></div></section>`;
};

// Eine Zeile in der Backup-Liste des iPhones.
const iosBackupRow = b => {
  const loc = langNow() === 'de' ? 'de-DE' : 'en-US';
  const when = b.when ? new Date(b.when).toLocaleString(loc, { dateStyle: 'medium', timeStyle: 'short' }) : '—';
  return `<div class="sr"><div><b>${esc(when)}</b><i>${fmtBytes(b.bytes || 0)} · ${fmtNum(b.files || 0)} ${t('filesUnit')}</i><i class="mono">${esc(b.id)}</i></div>` +
    `<span class="acts"><button class="btn b2 sm" data-act="iosCopy" data-path="${esc(b.path)}">${t('iosCopy')}</button>` +
    `<button class="btn b2 sm" data-act="openpath" data-path="${esc(b.path)}">${t('openFolder')}</button></span></div>`;
};

// iPhone-Bildschirm (Stufe 7): echter Stand und die lokalen Backups.
const connectIos = sw => {
  const h = head('connectT', 'connectSubIos', sw);
  const s = state.ios;
  const c = state.iosCopy || {};
  const live = !s
    ? `<section class="card"><p class="sub">${t('scanDev')}</p></section>`
    : s.error
      ? warnCard(t('errTitle'), esc(s.error))
      : `<section class="card"><div class="tt"><h2>${t('iosState')}</h2><span class="chip${s.connected ? ' ok' : ''}">${t(s.connected ? 'iosFound' : 'iosNotFound')}</span></div>` +
        `<p class="sub">${t(s.connected ? 'iosFoundD' : 'iosNoDevD')}</p>` +
        (s.devices && s.devices.length ? `<p class="mono">${esc(s.devices.join(' · '))}</p>` : '') + `</section>`;
  const list = s && s.backups && s.backups.length
    ? `<section class="card list"><div class="sr"><div><b>${t('iosBakT')}</b><i>${t('iosBakD')}</i></div></div>${s.backups.map(iosBackupRow).join('')}</section>`
    : (s && !s.error ? infoCard(t('iosT'), t('iosD')) : '');
  const bk = state.iosBk || {};
  const tls = state.iosTools;
  // Eigene Backup-Karte: ohne libimobiledevice gar nicht, ohne Apple-Dienst mit ehrlichem Hinweis.
  const backup = tls && tls.ok === false ? ''
    : tls && !tls.service
      ? `<section class="card"><div class="di"><div class="tt"><h2>${t('iosBkT')}</h2><span class="chip">${t('iosBkSvc')}</span></div>` +
        `<p class="sub">${t('iosBkSvcD')}</p>` +
        `<div class="chips"><button class="btn b2 sm" data-act="appleDownload">${t('iosBkDown')}</button></div></div></section>`
      : `<section class="card"><div class="di"><div class="tt"><h2>${t('iosBkT')}</h2>` +
        (bk.done ? `<span class="chip ok">${t('iosBkDone')}</span>` : bk.error ? `<span class="chip">${t('iosBkErr')}</span>` : '') + `</div>` +
        (bk.running || bk.done || bk.error
          ? `<div class="bar thick mt"><span style="width:${bk.running ? bk.pct : (bk.done ? 100 : 0)}%"></span></div>` +
            `<p class="sub mt">${bk.running ? `${t('iosBkBusy')} ${bk.pct} %` : (bk.done ? t('iosBkDone') : `${t('iosBkErr')}: ${esc(bk.error || '')}`)}</p>` +
            (bk.last ? `<p class="mono">${esc(bk.last)}</p>` : '') +
            (bk.dir ? `<p class="mono">${esc(bk.dir)}</p>` : '')
          : `<p class="sub">${t('iosBkD')}</p>` + (tls && tls.devices && tls.devices.length ? `<p class="sub">${t('iosBkWait')}</p>` : '')) +
        `<div class="chips"><button class="btn b2 sm" data-act="iosBackup">${bk.busy ? t('iosBkBusy') : t('iosBkBtn')}</button>` +
        (bk.done && bk.dir ? `<button class="btn b2 sm" data-act="openpath" data-path="${esc(bk.dir)}">${t('openFolder')}</button>` : '') + `</div>` +
        `<p class="sub">${t('iosBkNote')}</p></div></section>`;
  const msg = c.busy
    ? `<p class="sub">${t('iosCopying')}</p>`
    : c.res ? `<p class="sub">${t('iosCopied')}: ${fmtNum(c.res.files)} ${t('filesUnit')} · ${fmtBytes(c.res.bytes)}</p>`
      : c.err ? `<p class="sub">${esc(c.err)}</p>` : '';
  return h + live + msg + backup + list + hint('h2t', 'h2d') + ft('', `<button class="btn b2" data-act="iosScan">${t('refresh')}</button>`);
};

const connect = () => {
  const sw = connectSw();
  if (state.device === 'ios') return connectIos(sw);
  const h = head('connectT', 'connectSub', sw);
  if (state.scan === 'done') {
    const d = state.devices.find(x => x.state === 'device') || state.devices[0];
    // Nur Dateispeicher (MTP): Handy haengt am PC, USB-Debugging ist aus.
    const mtp = state.mtp && state.mtp.length
      ? devCard(state.mtp[0], `<span class="chip">${t('lvMtp')}</span>`, levels(LV_A, 1)) + infoCard(t('asMtpT'), t('asMtpD')) + mtpCopyCard()
      : '';
    const expBtn = `<button class="btn b2" data-act="openExplorer">${t('openExplorer')}</button>`;
    if (!d) return h + (mtp || infoCard(t('noneTitle'), t('noneSub'))) + hint('h3t', 'h3d') + ft('', (mtp ? expBtn : '') + scanBtn());
    if (d.state !== 'device') return h + devCard(d.model || t('unknownDev'), `<span class="chip">${t('dbgOff')}</span>`, levels(LV_A, -1)) + mtp + hint('h4t', 'h4d') + ft(`${t('serialNo')} <span class="mono">${d.serial}</span>`, scanBtn());
    const chips = `<span class="chip">${t('usbDebugOn')}</span>` + (d.android ? `<span class="chip">${t('vAndroid')} ${d.android}</span>` : '') +
      (d.batt != null ? `<span class="chip">${t('battery')} ${d.batt} %</span>` : '') +
      (d.total ? `<span class="chip">${fmtBytes(d.used || 0)} / ${fmtBytes(d.total)}</span>` : '');
    return h + devCard(d.model || t('unknownDev'), chips, levels(LV_A, 0)) + hint('h1t', 'h1d', btn('assistant', 'openAssistant', 'b2')) + ft(`${t('serialNo')} <span class="mono">${d.serial}</span>`, btn('select', 'next'));
  }
  if (state.scan === 'error') return h + warnCard(t('errTitle'), state.scanError) + ft('', scanBtn());
  return h + `<section class="card"><p class="sub">${t('scanDev')}</p></section>`;
};

// Rettungs-Assistent (Stufe 6): zeigt den ECHTEN Stand von Kabel, Display, USB-Debugging und MTP.
async function refreshAssistant() {
  if (!invoke || state.astBusy) return;
  state.astBusy = true;
  try { state.ast = await invoke('assistant_status', { serial: state.serial }); }
  catch (e) { state.ast = { error: String(e), adb_state: 'unknown', screen: 'unknown', mtp: [] }; }
  state.astBusy = false;
  // Handy gerade erst erkannt? Dann die Seriennummer nachziehen, damit "Weiter" klappt.
  if (state.ast && state.ast.adb_state === 'device' && !state.serial) { await scanDevices(); return; }
  if (state.screen === 'assistant') render();
}
// Solange der Assistent offen ist, alle 3 Sekunden nachsehen; sonst nichts tun.
let astTimer = null;
function astPoll(on) {
  if (on && !astTimer) astTimer = setInterval(() => { if (state.screen === 'assistant') refreshAssistant(); }, 3000);
  if (!on && astTimer) { clearInterval(astTimer); astTimer = null; }
}
const asChip = kind => `<span class="chip${kind === 'ok' ? ' ok' : ''}">${t(kind === 'ok' ? 'asStOk' : kind === 'wait' ? 'asStWait' : 'asStOff')}</span>`;

// MTP-Kopie (ohne USB-Debugging): Fotos/Videos, Dokumente und WhatsApp-Medien auf den PC holen.
async function startMtpCopy() {
  if (!invoke || state.mtpState.busy || !state.mtp || !state.mtp.length) return;
  if (!state.target) {
    const p = await invoke('pick_folder', { title: t('chooseFolder') }).catch(() => null);
    if (!p) return;
    state.target = p;
    store.set('ar-target', p);
    await updateFree();
  }
  state.mtpState = { busy: true, err: null, res: null };
  render();
  try {
    state.mtpState.res = await invoke('mtp_copy', { device: state.mtp[0], target: state.target, areas: ['photo', 'doc', 'chat'] });
  } catch (e) {
    state.mtpState.err = String(e);
  }
  state.mtpState.busy = false;
  render();
}

// Eigene Backups erstellen (libimobiledevice, idevicebackup2) - laeuft im Hintergrund,
// der Fortschritt wird jede Sekunde abgefragt.
async function startIosBackup() {
  if (!invoke || state.iosBk.busy) return;
  if (!state.target) {
    const p = await invoke('pick_folder', { title: t('chooseFolder') }).catch(() => null);
    if (!p) return;
    state.target = p;
    store.set('ar-target', p);
    await updateFree();
  }
  state.iosBk = { busy: true, running: true, pct: 0, last: '', dir: '', error: null, done: false };
  render();
  try {
    state.iosBk.dir = await invoke('ios_backup_start', { target: state.target });
  } catch (e) {
    state.iosBk = { busy: false, running: false, pct: 0, last: '', dir: '', error: String(e), done: false };
    render();
    return;
  }
  pollIosBackup();
}
async function pollIosBackup() {
  if (!invoke) return;
  try {
    const s = await invoke('ios_backup_state');
    state.iosBk = { busy: !!s.running, running: !!s.running, pct: s.pct || 0, last: s.last || '', dir: s.dir || state.iosBk.dir, error: s.error || null, done: !!s.done };
  } catch (e) {
    state.iosBk = { busy: false, running: false, pct: 0, last: '', dir: state.iosBk.dir, error: String(e), done: false };
  }
  if (state.screen === 'connect') render();
  if (state.iosBk.running) setTimeout(pollIosBackup, 1000);
  else if (state.iosBk.done) { state.ios = null; loadIos(); }
}
async function openAppleDownload() {
  if (!invoke) return;
  try { await invoke('open_apple_download'); } catch (e) { /* Browser blieb zu */ }
}

// iPhone (Stufe 7): echte Erkennung plus die lokalen Backups auf diesem PC.
async function loadIos() {
  if (!invoke || state.iosBusy) return;
  state.iosBusy = true;
  try { state.ios = await invoke('ios_status'); }
  catch (e) { state.ios = { error: String(e), connected: false, devices: [], backups: [], roots: [] }; }
  // Eigene iPhone-Werkzeuge (libimobiledevice): sind sie da und erreichen sie das Geraet?
  try { state.iosTools = await invoke('ios_tools_status'); } catch (e) { state.iosTools = null; }
  state.iosBusy = false;
  if (state.screen === 'connect' && state.device === 'ios') render();
}
async function startIosCopy(path) {
  if (!invoke || !path || state.iosCopy.busy) return;
  if (!state.target) {
    const p = await invoke('pick_folder', { title: t('chooseFolder') }).catch(() => null);
    if (!p) return;
    state.target = p;
    store.set('ar-target', p);
    await updateFree();
  }
  state.iosCopy = { busy: true, err: null, res: null };
  render();
  try { state.iosCopy.res = await invoke('ios_copy_backup', { source: path, target: state.target }); }
  catch (e) { state.iosCopy.err = String(e); }
  state.iosCopy.busy = false;
  render();
}

// scrcpy (Stufe 6): Handy-Bild in einem eigenen Fenster, bedienbar mit Maus und Tastatur.
const mirState = { busy: false, err: null };
async function startScrcpy() {
  if (!invoke || mirState.busy) return;
  mirState.busy = true;
  mirState.err = null;
  render();
  try { await invoke('open_scrcpy', { serial: state.serial }); }
  catch (e) { mirState.err = String(e); }
  mirState.busy = false;
  render();
}

const assistant = () => {
  const h = head('astT', 'astS');
  const s = state.ast;
  const adb = s && s.adb_state ? s.adb_state : 'unknown'; // Rust liefert snake_case
  const mtp = (s && s.mtp) || [];
  const name = s && s.model ? s.model : (mtp[0] || '');
  const line = !s ? t('scanDev')
    : s.error ? String(s.error)
      : adb === 'device' ? t('asAdbOk')
        : adb === 'unauthorized' ? t('asAdbUnauth')
          : adb === 'offline' ? t('asAdbOffline')
            : mtp.length ? t('asMtpFound')
              : t('asAdbNone');
  const scr = s && s.screen ? s.screen : 'unknown';
  const sdk = s && s.sdk ? s.sdk : 0;
  const live = `<section class="card"><div class="tt"><h2>${t('asLive')}</h2><span class="chip${adb === 'device' ? ' ok' : ''}">${esc(line)}</span></div>` +
    `<p class="sub"><span class="chip">${t(scr === 'on' ? 'screenOn' : scr === 'off' ? 'screenDark' : 'screenUnknown')}</span>${name ? ` · <span class="mono">${esc(name)}</span>` : ''}</p></section>`;
  const found = adb === 'device' || adb === 'unauthorized' || adb === 'offline' || mtp.length > 0;
  const step = (i, chip) => `<div class="lv"><span class="n ac">${i}</span><div><b>${t('as' + i + 't')}</b><i>${t('as' + i + 'd')}</i></div>${chip || ''}</div>`;
  // Schritt 1 = Kabel/Geraet, Schritt 2 = Bild (nur bei erkanntem Display abhakbar), Schritt 3 = Debugging.
  const steps = `<section class="card stack">` +
    step(1, found ? asChip('ok') : asChip('off')) +
    step(2, scr === 'on' ? asChip('ok') : '') +
    step(3, adb === 'device' ? asChip('ok') : adb === 'unauthorized' ? asChip('wait') : asChip('off')) +
    `</section>`;
  const mtpBox = mtp.length && adb !== 'device'
    ? `<section class="card"><div class="di"><div class="tt"><h2>${esc(mtp[0])}</h2><span class="chip">${t('lvMtp')}</span></div><p class="sub">${t('asMtpD')}</p><button class="btn b2 sm" data-act="openExplorer">${t('openExplorer')}</button></div></section>`
    : '';
  // scrcpy 5 verlangt Android 5.0 (API 21): darunter ehrlich sagen statt Knopf zeigen.
  const mirror = adb === 'device'
    ? (sdk > 0 && sdk < 21
      ? `<section class="card"><div class="di"><div class="tt"><h2>${t('scrT')}</h2></div><p class="sub">${t('scrOld')}</p></div></section>`
      : `<section class="card"><div class="di"><div class="tt"><h2>${t('scrT')}</h2></div><p class="sub">${t('scrD')}</p>` +
        (mirState.err ? `<p class="sub">${esc(mirState.err)}</p>` : '') +
        `<button class="btn b2 sm" data-act="scrcpy">${t(mirState.busy ? 'scrBusy' : 'scrBtn')}</button></div></section>`)
    : '';
  const right = adb === 'device' ? btn('select', 'next') : `<button class="btn b2" data-act="asCheck">${t('reconnect')}</button>`;
  return h + live + steps + mtpBox + mirror + hint('astHt', 'astHd') + ft(btn('connect', 'back', 'b2'), right);
};

// Platz-Warnung mit echten Zahlen (nur wenn der freie Platz nicht reicht).
const spaceCard = need => warnCard(t('spaceWarnT'),
  `${fmtBytes(need)} ${t('spaceNeed')} · ${fmtBytes(state.free)} ${t('freeLabel')} · ${fmtBytes(need - state.free)} ${t('spaceMissing')}. ${t('spaceWarnD')}`);

// Abhakbare Checkliste "Vorher pruefen" (Haekchen bleiben gespeichert).
const checkCard = () => {
  const done = state.checks.filter(Boolean).length;
  const rows = CHECKS.map((k, i) => `<label class="sr"><div><b>${t(k)}</b></div><input type="checkbox" data-check="${i}"${state.checks[i] ? ' checked' : ''}></label>`).join('');
  return `<section class="card list"><div class="sr"><div><b>${t('warnT')}</b><i>${t('warnD')}</i></div><span class="chip">${fmtNum(done)} / ${CHECKS.length}</span></div>` + rows +
    `<div class="sr"><div><i>${esc(state.checkMsg || t('ckNote'))}</i></div><span class="acts"><button class="btn b2 sm" data-act="checkPrint">${t('ckPrint')}</button></span></div></section>`;
};

// Dieselbe Liste als saubere HTML-Datei (im Browser druckbar) fuer den Zielordner.
const checkReportHtml = () => {
  const rows = CHECKS.map((k, i) => `<tr><td style="width:34px;font-size:18px">${state.checks[i] ? '☑' : '☐'}</td><td>${esc(t(k))}</td></tr>`).join('');
  return `<!DOCTYPE html>
<html lang="${langNow()}"><head><meta charset="utf-8"><title>${esc(t('ckDocT'))}</title>
<style>
body{font:15px/1.55 "Segoe UI",system-ui,sans-serif;background:#f4f6f9;color:#111827;margin:0;padding:40px}
.wrap{max-width:680px;margin:0 auto}h1{font-size:26px;letter-spacing:-.02em;margin:0 0 4px}
p.s{color:#5b6575;margin:0 0 24px}table{width:100%;border-collapse:collapse;background:#fff;border-radius:14px;overflow:hidden}
td{padding:14px 16px;border-bottom:1px solid #e6eaf0;vertical-align:top}tr:last-child td{border-bottom:0}
small{color:#5b6575;display:block;margin-top:24px}
</style></head><body><div class="wrap">
<h1>${esc(t('ckDocT'))}</h1><p class="s">${esc(t('ckDocSub'))}</p>
<table>${rows}</table>
<p class="s">${esc(t('ckDocDate'))} ${esc(new Date().toLocaleString(langNow() === 'de' ? 'de-DE' : 'en-US'))}</p>
<small>${esc(t('ckDocNote'))}</small>
</div></body></html>`;
};
async function printChecklist() {
  if (!invoke) return;
  let dir = state.target;
  if (!dir) {
    dir = await invoke('pick_folder', { title: t('chooseFolder') }).catch(() => null);
    if (!dir) return;
  }
  const d = new Date();
  const stamp = `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}_${pad2(d.getHours())}${pad2(d.getMinutes())}`;
  const name = (langNow() === 'de' ? 'Android-Rescue-Checkliste-' : 'Android-Rescue-checklist-') + stamp + '.html';
  try {
    await invoke('write_report', { target: dir, name, content: checkReportHtml() });
    state.checkMsg = `${t('ckSaved')}: ${name}`;
  } catch (e) {
    state.checkMsg = `${t('ckFail')}: ${e}`;
  }
  render();
}

const select = () => {
  const h = head('selT', 'selS');
  if (state.catsState === 'error') {
    return h + warnCard(t('catsErrTitle'), state.catsError) + ft('', `<button class="btn b2" data-act="rescan">${t('refresh')}</button>`);
  }
  const busy = state.catsState !== 'done';
  const anyArea = CATS.some(([id]) => state.picked[id]);
  const grid = `<div class="grid">${CATS.map(([id, icon, name]) => {
    const on = !!state.picked[id];
    const text = busy ? t('counting') : catMeta(state.cats && state.cats[id]);
    return `<label class="cat${on ? ' sel' : ''}"><span class="ico">${ic(icon)}</span><span class="tx"><b>${nb(t(name))}</b><i>${meta(text)}</i></span><input type="checkbox" data-catbox="${id}"${on ? ' checked' : ''}></label>`;
  }).join('')}</div>`;
  const parts = [`${t('target')} ${state.target ? `<span class="mono tx2">${state.target}</span>` : t('noFolder')}`];
  const tb = totalBytes();
  if (!busy && tb > 0) parts.push(`${t('totalLabel')} ${fmtBytes(tb)}`);
  if (state.free != null) parts.push(`${t('freeLabel')} ${fmtBytes(state.free)}`);
  // "Nur Neues": zeigen, ab wann gesichert wird.
  if (state.onlyNew) {
    const since = lastRunFor(state.target);
    parts.push(since ? `${t('onlyNewSince')} ${new Date(since).toLocaleDateString(langNow() === 'de' ? 'de-DE' : 'en-US')}` : t('onlyNewFirst'));
  }
  const left = `<span>${parts.join(' · ')}</span> <button class="btn b2 sm" data-act="pick">${t('change')}</button>`;
  // Reicht der freie Platz fuer die gewaehlten Bereiche? Dann ehrlich warnen und nachfragen.
  const noSpace = !busy && tb > 0 && state.free != null && tb > state.free;
  const right = state.target && !busy && anyArea
    ? `<button class="btn" data-act="start">${t(noSpace ? 'startAnyway' : 'start')}</button>`
    : (state.target && !busy ? '' : `<button class="btn" data-act="pick">${t('chooseFolder')}</button>`);
  return h + grid + (noSpace ? spaceCard(tb) : '') + (state.enc ? hint('encWarnT', 'encWarnD') : '') + checkCard() + ft(left, right);
};

const progress = () => {
  const h = head('prT', 'prS');
  const r = state.rescue;
  if (!r) return h + infoCard(t('noRescueT'), t('noRescueD')) + ft(btn('select', 'back', 'b2'), '');
  if (r.state === 'error') return h + warnCard(t('rescueErrTitle'), r.error) + ft(btn('select', 'back', 'b2'), '');
  if (r.state === 'exporting') {
    const a = r.apk;
    const line = a && a.total > 0 ? `<p class="sub">${t('apkRunning')} ${fmtNum(a.done)} / ${fmtNum(a.total)}</p>` : '';
    return head('prT', 'prS') + `<section class="card"><p class="sub">${t('expRunning')}</p>${line}</section>` + ft(`<span class="mono">${state.target}</span>`, '');
  }
  if (r.state === 'dupcheck') {
    return head('prT', 'prS') + `<section class="card"><p class="sub">${t('dupCheck')}</p></section>` + ft(`<span class="mono">${state.target}</span>`, '');
  }
  if (r.state === 'ask') {
    // Wiederaufnahme: im Ziel liegen schon Dateien (gleicher Pfad oder gleicher Inhalt) - weiter oder neu?
    const pre = r.skippedBytes + (r.dup ? r.dup.bytes : 0); // schon vorhanden + Duplikate
    const open = Math.max(0, r.totalBytes - pre);
    const cnt = r.existing > 0
      ? `${fmtNum(r.existing)} / ${fmtNum(r.files.length)} ${t('filesUnit')}`
      : `${fmtNum(r.dup ? r.dup.count : 0)} / ${fmtNum(r.files.length)} ${t('filesUnit')}`;
    const sub = r.existing > 0
      ? `${fmtBytes(pre)} ${t('alreadyThere')} · ${fmtBytes(open)} ${t('stillOpen')}`
      : `${fmtBytes(open)} ${t('stillOpen')}`;
    const dupLine = r.dup && r.dup.count > 0 ? `<p class="sub">${t('dupFound')}: ${fmtNum(r.dup.count)} ${t('filesUnit')} · ${fmtBytes(r.dup.bytes)}</p>` : '';
    const nums = `<section class="card"><div class="di"><div class="tt"><h2>${cnt}</h2></div><p class="sub">${sub}</p>${dupLine}</div></section>`;
    return head('resumeT', 'resumeD') + nums + ft(`<span class="mono">${state.target}</span>`,
      `<button class="btn b2" data-act="freshAll">${t('resumeNew')}</button><button class="btn" data-act="contAll">${t('resumeGo')}</button>`);
  }
  const total = r.totalBytes, done = r.doneBytes;
  const pct = total > 0 ? Math.min(100, Math.round(done / total * 100)) : (r.state === 'done' ? 100 : 0);
  const remain = r.speed > 0 ? Math.max(0, (total - done) / r.speed) : 0;
  const stat = total > 0 ? `${fmtBytes(done)} / ${fmtBytes(total)}` + (r.state === 'running' && remain > 0 ? ` · ${t('etaLeft')} ${fmtDuration(remain)}` : '') : t('counting');
  const areas = FILE_AREAS.filter(a => r.areaTotals[a]);
  const cur = r.files[r.index];
  const areaIdx = r.state === 'done' ? areas.length : (cur ? areas.indexOf(cur.area) + 1 : 0);
  const top = `<section class="card prcard"><div><div class="big">${pct} %</div><i>${stat}</i></div><div class="grow"><div class="bar thick"><span style="width:${pct}%"></span></div><div class="between"><span class="chip ok">${t(verifyOn() ? 'chk' : (shaOk() ? 'noChk' : 'noChkOld'))}</span><span class="mono">${t('areaOf')} ${areaIdx} / ${areas.length}${r.speed > 0 ? ' · ' + speedStr(r.speed) : ''}${r.skipped > 0 ? ' · ' + fmtNum(r.skipped) + ' ' + t('alreadyThere') : ''}${r.freeNow != null ? ' · ' + t('freeLabel') + ' ' + fmtBytes(r.freeNow) : ''}</span></div><div class="mono mt">${t('now')} ${cur ? toRel(cur.path) : (r.state === 'done' ? t('sDone') : '')}</div></div></section>`;
  const rows = `<section class="card list">${areas.map(a => {
    const at = r.areaTotals[a] || { bytes: 0, files: 0 };
    const ad = r.areaDone[a] || 0;
    const ap = at.bytes > 0 ? Math.min(100, Math.round(ad / at.bytes * 100)) : (r.areaFilesDone[a] >= at.files ? 100 : 0);
    const st = (at.files > 0 && r.areaFilesDone[a] >= at.files) ? 'sDone' : (cur && cur.area === a ? 'sRun' : 'sWait');
    return `<div class="pr"><span>${nb(t(CAT_NAME[a]))}</span><div class="bar"><span style="width:${ap}%"></span></div><span class="chip${st === 'sDone' ? ' ok' : ''}">${t(st)}</span></div>`;
  }).join('')}</section>`;
  const right = r.state === 'done'
    ? btn('done', 'next')
    : (r.state === 'paused' ? `<button class="btn b2" data-act="resume">${t('cont')}</button>` : `<button class="btn b2" data-act="pause">${t('pause')}</button>`) + `<button class="btn b2" data-act="cancel">${t('cancel')}</button>`;
  const paused = r.state === 'paused' ? warnCard(t('pausedT'), r.error || t('pausedD')) : '';
  return h + paused + top + rows + ft(`<span class="mono">${state.target}</span>`, right);
};

// Export-Karte fuer "Fertig" (nur Bereiche mit echten Zahlen)
const expCard = r => {
  const e = r.exp || {};
  const items = [[t('contactsUnit'), e.contacts], [t('calUnit'), e.calendars], [t('smsUnit'), e.sms], [t('callsUnit'), e.calls], [t('appsUnit'), e.apps]].filter(([, n]) => n > 0);
  if (!items.length) return '';
  return `<section class="card list"><div class="sr"><div><b>${t('expTitle')}</b><i>${t('expD')}</i></div><span class="mono">Export</span></div>` +
    items.map(([n, v]) => `<div class="sr"><div><b>${n}</b></div><span class="mono">${fmtNum(v)}</span></div>`).join('') + '</section>';
};

// Karte fuer die mitgesicherten APKs
const apkCard = r => {
  const a = r.apk;
  if (!a || (!a.files && !a.err)) return '';
  const body = a.err ? `<p class="sub">${esc(a.err)}</p>`
    : `<p class="sub">${t('apkDone')}: ${fmtNum(a.files)} ${t('appsUnit')} · ${fmtBytes(a.bytes || 0)}</p>`;
  return `<section class="card list"><div class="sr"><div><b>${t('apkDone')}</b><i>${t('apkNote')}</i></div><span class="mono">APKs</span></div><div class="sr"><div>${body}</div></div></section>`;
};

const done = () => {
  const r = state.rescue || {};
  const errors = r.errors || 0;
  const title = errors > 0 ? t('dnErr') : t('dnOk');
  const sub = errors > 0 ? t('dnErrD') : (verifyOn() ? t('dnOkD') : t('dnNoChk'));
  const stats = [[fmtBytes(r.doneBytes || 0), t('st1l')], [fmtNum(r.filesDone || 0), t('st2l')], [fmtDuration(r.elapsed || 0), t('st3l')], [String(errors), t('st4l')]];
  return head('dnT', 'dnS') +
    `<section class="card herocard"><span class="ck">${ic(errors > 0 ? 'warn' : 'check', 28)}</span><div class="grow"><h2>${title}</h2><i>${sub}</i></div><button class="btn" data-act="open">${t('openFolder')}</button></section>` +
    `<div class="stat">${stats.map(([v, l]) => `<div class="card"><div class="big s2">${v}</div><i>${l}</i></div>`).join('')}</div>` +
    (r.exp && r.exp.error ? warnCard(t('expErrT'), r.exp.error) : '') +
    expCard(r) +
    apkCard(r) +
    (!shaOk() && state.verify && !state.quick ? `<section class="card list"><div class="sr"><div><b>${t('chks')}</b><i>${t('noChkOld')}</i></div></div></section>` : '') +
    (r.dup && r.dup.unsupported ? `<section class="card list"><div class="sr"><div><b>${t('dedupe')}</b><i>${t('dupOld')}</i></div></div></section>` : '') +
    (state.enc ? `<section class="card list"><div class="sr"><div><b>${t('encOn')}</b><i>${t('encEnd')}</i></div><span class="mono">.arf</span></div></section>` : '') +
    `<section class="card list"><div class="sr"><div><b>${t('dest')}</b><i>${t('dnPlaceD')}</i></div><span class="mono">${state.target}</span></div>` +
    (r.skipped ? `<div class="sr"><div><b>${t('preExisting')}</b><i>${r.dupHit ? `${fmtNum(r.dupHit)} ${t('dupSkipped')}` : ''}</i></div><span class="mono">${fmtNum(r.skipped)} · ${fmtBytes(r.skippedBytes || 0)}</span></div>` : '') +
    (r.oldSkip && r.oldSkip.count ? `<div class="sr"><div><b>${t('onlyNewSkipped')}</b><i>${t('onlyNewSkippedD')}</i></div><span class="mono">${fmtNum(r.oldSkip.count)} · ${fmtBytes(r.oldSkip.bytes)}</span></div>` : '') +
    (r.reportPath ? `<div class="sr"><div><b>${t('report')}</b><i>${t('reportD')}</i></div><span class="mono">${reportBase(r.reportPath)}</span></div>` : '') +
    `</section>` +
    ft('', btn('connect', 'newRescue', 'b2'));
};

const seg = (attr, cur, opts) => `<span class="sg">${opts.map(([v, l]) => `<button class="seg${cur === v ? ' on' : ''}" data-${attr}="${v}">${l}</button>`).join('')}</span>`;
const row = (n, d, ctl) => `<div class="sr"><div><b>${t(n)}</b><i>${d}</i></div>${ctl}</div>`;

const settings = () => head('setT', 'setS') +
  '<section class="card list">' +
  row('lang', t('langD'), seg('set-lang', state.lang, [['system', t('system')], ['de', 'Deutsch'], ['en', 'English']])) +
  row('appear', t('appearD'), seg('set-theme', state.theme, [['system', t('system')], ['light', t('light')], ['dark', t('dark')]])) +
  row('dest', state.target ? `<span class="mono">${state.target}</span>` : t('noFolder'), `<button class="btn b2 sm" data-act="pick">${t('change')}</button>`) +
  row('chks', t('chksD'), `<input type="checkbox" data-set-verify${state.verify ? ' checked' : ''}>`) +
  row('first', t('firstD'), `<input type="checkbox" data-set-first${state.first ? ' checked' : ''}>`) +
  row('openAfter', t('openAfterD'), `<input type="checkbox" data-set-open${state.openAfter ? ' checked' : ''}>`) +
  row('quick', t('quickD'), `<input type="checkbox" data-set-quick${state.quick ? ' checked' : ''}>`) +
  row('report', t('reportD'), `<input type="checkbox" data-set-report${state.report ? ' checked' : ''}>`) +
  row('apk', t('apkD'), `<input type="checkbox" data-set-apk${state.apk ? ' checked' : ''}>`) +
  row('bydate', t('bydateD'), `<input type="checkbox" data-set-bydate${state.bydate ? ' checked' : ''}>`) +
  row('dedupe', t('dedupeD'), `<input type="checkbox" data-set-dedupe${state.dedupe ? ' checked' : ''}>`) +
  row('onlyNew', t('onlyNewD'), `<input type="checkbox" data-set-onlynew${state.onlyNew ? ' checked' : ''}>`) +
  row('enc', t('encD'), `<input type="checkbox" data-set-enc${state.enc ? ' checked' : ''}>`) +
  (state.enc ? row('encPassL', t('encPassD'), `<input type="password" data-set-pass value="${esc(state.pass)}" autocomplete="new-password">`) : '') +
  row('restore', t('restoreD'), `<button class="btn b2 sm" data-go="restore">${t('restoreOpen')}</button>`) +
  row('hist', t('histD'), `<button class="btn b2 sm" data-go="history">${t('histOpen')}</button>`) +
  row('gd', t('gdD'), `<button class="btn b2 sm" data-go="guides">${t('gdOpen')}</button>`) +
  row('about', t('aboutD'), `<button class="btn b2 sm" data-go="about">${t('aboutOpen')}</button>`) +
  row('log', state.logMsg || t('logD'), `<button class="btn b2 sm" data-act="log">${t('logOpen')}</button>`) +
  '</section>' + ft('', btn('connect', 'finish'));

// Ueber-Bildschirm (Stufe 8): Version, Ersteller, Lizenz und die mitgelieferten Werkzeuge.
const aboutRow = (k, v) => `<div class="sr"><div><b>${t(k)}</b><i>${esc(v)}</i></div></div>`;
const about = () => head('abT', 'abS') +
  '<section class="card list">' +
  aboutRow('abVer', '0.1.1') +
  aboutRow('abAuthor', 'xNeophytex') +
  aboutRow('abLic', t('abLicD')) +
  aboutRow('abTools', t('abToolsD')) +
  aboutRow('privacy', t('privacy')) +
  '</section>' + ft(btn('settings', 'back', 'b2'), '');

// Verlauf frueherer Rettungen (Stufe 5)
const history = () => {
  const h = head('histT', 'histS');
  if (!state.history.length) return h + infoCard(t('histNoneT'), t('histNoneD')) + ft(btn('settings', 'back', 'b2'), '');
  const loc = langNow() === 'de' ? 'de-DE' : 'en-US';
  const rows = state.history.map(e => {
    const when = new Date(e.when || 0).toLocaleString(loc, { dateStyle: 'medium', timeStyle: 'short' });
    const meta = [
      e.device || t('unknownDev'),
      fmtBytes(e.bytes || 0),
      `${fmtNum(e.files || 0)} ${t('filesUnit')}`,
      fmtDuration(e.duration || 0),
      e.skipped ? `${fmtNum(e.skipped)} ${t('alreadyThere')}` : '',
      e.errors ? `${e.errors} ${t('st4l')}` : ''
    ].filter(Boolean).join(' · ');
    return `<div class="sr"><div><b>${esc(when)}</b><i>${esc(meta)}</i><i class="mono">${esc(e.target || '')}</i></div><button class="btn b2 sm" data-act="openpath" data-path="${esc(e.target || '')}">${t('openFolder')}</button></div>`;
  }).join('');
  return h + `<section class="card list">${rows}</section>` + ft('', btn('settings', 'back', 'b2'));
};

// Wiederherstellen-Bildschirm (Dateien zurueck aufs Handy)
const restore = () => {
  const h = head('rsT', 'rsS');
  const r = state.rs;
  const dev = state.devices.find(x => x.state === 'device');
  const phone = dev
    ? `<div class="sr"><div><b>${esc(dev.model || t('unknownDev'))}</b><i>${t('rsFound')}${dev.android ? ' · ' + t('vAndroid') + ' ' + esc(dev.android) : ''}</i></div><span class="chip ok">${t('connected')}</span></div>`
    : `<div class="sr"><div><b>${t('rsPhone')}</b><i>${t('rsNoPhone')}</i></div><button class="btn b2 sm" data-act="rsscan">${t('refresh')}</button></div>`;
  const src = `<div class="sr"><div><b>${t('rsSrc')}</b><i class="mono">${state.rsSource ? esc(state.rsSource) : t('rsNoSrc')}</i></div><button class="btn b2 sm" data-act="rspick">${t('change')}</button></div>`;
  const sum = r && r.items ? r.items.reduce((s, i) => s + (i.size || 0), 0) : 0;
  const counts = r && r.items && r.items.length
    ? `<div class="sr"><div><b>${t('rsItems')}</b><i>${fmtNum(r.items.length)} ${t('filesUnit')} · ${fmtBytes(sum)}</i></div></div>` : '';
  const pct = r && r.items && r.items.length ? Math.round((r.done || 0) / r.items.length * 100) : 0;
  const prog = r && (r.busy || r.finished)
    ? `<section class="card"><div class="tt"><h2>${t(r.busy ? 'rsRunning' : 'rsDone')}</h2><span class="chip ok">${pct} %</span></div>` +
      `<div class="bar thick mt"><span style="width:${pct}%"></span></div>` +
      `<p class="sub mt">${fmtNum(r.done || 0)} / ${fmtNum(r.items.length)} ${t('filesUnit')} · ${fmtBytes(r.bytes || 0)}${r.errors ? ' · ' + fmtNum(r.errors) + ' ' + t('st4l') : ''}</p>` +
      `</section>`
    : '';
  const err = r && r.err ? warnCard(t('rsErr'), esc(r.err)) : '';
  const v = r && r.verify;
  const ver = !v ? '' : (v.error
    ? warnCard(t('rsVerifyErr'), esc(v.error))
    : `<section class="card"><div class="tt"><h2>${t('rsVerifyT')}</h2><span class="chip${v.ok === v.checked ? ' ok' : ''}">${fmtNum(v.ok || 0)} / ${fmtNum(v.checked || 0)}</span></div>` +
      `<p class="sub">${t(v.ok === v.checked ? 'rsVerifyOk' : 'rsVerifyBad')}</p>` +
      (v.bad && v.bad.length ? `<p class="mono">${esc(v.bad.slice(0, 5).join(' · '))}${v.bad.length > 5 ? ' …' : ''}</p>` : '') + `</section>`);
  const right = dev && state.rsSource && r && r.items && r.items.length && !r.busy
    ? `<button class="btn" data-act="rsstart">${t('rsStart')}</button>` : '';
  const pw = `<div class="sr"><div><b>${t('rsPass')}</b><i>${t('rsPassD')}</i></div><input type="password" data-set-rspass value="${esc(state.rsPass)}" autocomplete="off"></div>`;
  return h + `<section class="card list">${phone}${src}${pw}${counts}</section>` + err + prog + ver + hint('rsNoteT', 'rsNoteD') + ft(btn('settings', 'back', 'b2'), right);
};

// Anleitungen pro Hersteller (USB-Debugging einschalten)
const guides = () => head('gdT', 'gdS') +
  '<section class="card list">' +
  aboutRow('gdSamT', t('gdSamD')) +
  aboutRow('gdXiaT', t('gdXiaD')) +
  aboutRow('gdPixT', t('gdPixD')) +
  '</section>' + hint('gdTipT', 'gdTipD') + ft(btn('settings', 'back', 'b2'), '');

const SCREENS = { connect, assistant, select, progress, done, settings, history, about, guides, restore };

// Zeichnen
function render() {
  document.documentElement.dataset.theme = themeNow();
  document.documentElement.lang = langNow();
  const view = $('#view');
  view.innerHTML = SCREENS[state.screen]();
  view.scrollTop = 0;
  const a = STEP_OF[state.screen];
  $('#steps').innerHTML = STEPS.map(([s, k], i) => `<button class="st${i === a ? ' on' : i < a ? ' dn' : ''}" data-go="${s}"><span class="n">${i < a ? ic('check', 14) : i + 1}</span>${t(k)}</button>`).join('');
  $('#themeLbl').textContent = themeNow() === 'dark' ? t('light') : t('dark');
  $('#setLbl').textContent = t('settings');
  $('#privacy').textContent = t('privacy');
  if (state.screen === 'connect' && state.device === 'android' && state.scan === 'idle') scanDevices();
  if (state.screen === 'connect' && state.device === 'ios' && !state.ios && !state.iosBusy) loadIos();
  if (state.screen === 'assistant' && !state.ast && !state.astBusy) refreshAssistant();
  astPoll(state.screen === 'assistant');
  if (state.screen === 'select' && state.catsState === 'idle' && state.serial && state.catsSerial !== state.serial) scanCategories();
  if (state.screen === 'restore' && state.rs === null && !state.rsBusy) loadRestore();
}

// Klicks (Navigation, Geraet, Sprache, Darstellung, Zielordner)
document.addEventListener('click', async e => {
  const el = e.target.closest('[data-go],[data-dev],[data-set-lang],[data-set-theme],[data-act]');
  if (!el) return;
  const d = el.dataset;
  if (d.act === 'pick') { await pickFolder(); return; }
  if (d.act === 'rescan') { state.catsState = 'idle'; state.catsSerial = null; render(); return; }
  if (d.act === 'start') { startRescue(); return; }
  if (d.act === 'asCheck') { refreshAssistant(); return; }
  if (d.act === 'scrcpy') { startScrcpy(); return; }
  if (d.act === 'mtpCopy') { startMtpCopy(); return; }
  if (d.act === 'iosScan') { state.ios = null; state.iosCopy = { busy: false, err: null, res: null }; loadIos(); return; }
  if (d.act === 'iosCopy') { startIosCopy(d.path); return; }
  if (d.act === 'iosBackup') { startIosBackup(); return; }
  if (d.act === 'appleDownload') { openAppleDownload(); return; }
  if (d.act === 'log') { exportLog(); return; }
  if (d.act === 'checkPrint') { printChecklist(); return; }
  if (d.act === 'rsscan') { state.scan = 'idle'; await scanDevices(); return; }
  if (d.act === 'rspick') { pickRestore(); return; }
  if (d.act === 'rsstart') { startRestore(); return; }
  if (d.act === 'openExplorer') { if (invoke) { try { await invoke('open_explorer_devices'); } catch (e) { /* Explorer bleibt zu */ } } return; }
  if (d.act === 'contAll') { startCopy(true); return; }
  if (d.act === 'freshAll') { startCopy(false); return; }
  if (d.act === 'pause') { if (state.rescue) { state.rescue.state = 'paused'; render(); } return; }
  if (d.act === 'resume') { if (state.rescue) { state.rescue.state = 'running'; state.rescue.error = null; state.rescue.failRun = 0; render(); loopRescue(); } return; }
  if (d.act === 'cancel') { if (state.rescue) state.rescue.state = 'cancelled'; state.screen = 'select'; render(); return; }
  if (d.act === 'open') { if (invoke && state.target) { try { await invoke('open_folder', { path: state.target }); } catch (e) { /* Ordner bleibt zu */ } } return; }
  if (d.act === 'openpath') { if (invoke && d.path) { try { await invoke('open_folder', { path: d.path }); } catch (e) { /* Ordner bleibt zu */ } } return; }
  if (d.go) { state.screen = d.go; if (d.go === 'connect') state.scan = 'idle';   if (d.go === 'assistant') { state.ast = null; mirState.err = null; } }
  if (d.dev) { state.device = d.dev; if (d.dev === 'android') state.scan = 'idle'; }
  if (d.act === 'scan') state.scan = 'idle';
  if (d.setLang) { state.lang = d.setLang; store.set('ar-lang', d.setLang); }
  if (d.setTheme) { state.theme = d.setTheme; store.set('ar-theme', d.setTheme); }
  render();
});
$('#themeBtn').addEventListener('click', () => {
  state.theme = themeNow() === 'dark' ? 'light' : 'dark';
  store.set('ar-theme', state.theme);
  render();
});
document.addEventListener('change', e => {
  const tgt = e.target;
  if (tgt.matches('[data-set-verify]')) { state.verify = tgt.checked; store.set('ar-verify', state.verify ? '1' : '0'); return; }
  if (tgt.matches('[data-set-open]')) { state.openAfter = tgt.checked; store.set('ar-open', state.openAfter ? '1' : '0'); return; }
  if (tgt.matches('[data-set-quick]')) { state.quick = tgt.checked; store.set('ar-quick', state.quick ? '1' : '0'); return; }
  if (tgt.matches('[data-set-report]')) { state.report = tgt.checked; store.set('ar-report', state.report ? '1' : '0'); return; }
  if (tgt.matches('[data-set-first]')) { state.first = tgt.checked; store.set('ar-first', state.first ? '1' : '0'); return; }
  if (tgt.matches('[data-set-apk]')) { state.apk = tgt.checked; store.set('ar-apk', state.apk ? '1' : '0'); return; }
  if (tgt.matches('[data-set-bydate]')) { state.bydate = tgt.checked; store.set('ar-bydate', state.bydate ? '1' : '0'); return; }
  if (tgt.matches('[data-set-dedupe]')) { state.dedupe = tgt.checked; store.set('ar-dedupe', state.dedupe ? '1' : '0'); return; }
  if (tgt.matches('[data-set-onlynew]')) { state.onlyNew = tgt.checked; store.set('ar-only', state.onlyNew ? '1' : '0'); return; }
  if (tgt.matches('[data-set-enc]')) { state.enc = tgt.checked; store.set('ar-enc', state.enc ? '1' : '0'); if (!state.enc) state.pass = ''; render(); return; }
  if (tgt.matches('[data-check]')) {
    const i = Number(tgt.dataset.check);
    if (i >= 0 && i < CHECKS.length) {
      state.checks[i] = tgt.checked;
      state.checkMsg = null;
      store.set('ar-check', JSON.stringify(state.checks));
      render();
    }
    return;
  }
  const box = e.target.closest('[data-catbox]');
  if (box) { state.picked[box.dataset.catbox] = box.checked; store.set('ar-areas', JSON.stringify(state.picked)); render(); }
});
// Passwoerter bleiben nur im Arbeitsspeicher - nie im localStorage.
document.addEventListener('input', e => {
  const tgt = e.target;
  if (tgt.matches('[data-set-pass]')) { state.pass = tgt.value; return; }
  if (tgt.matches('[data-set-rspass]')) { state.rsPass = tgt.value; return; }
});
sysDark.addEventListener('change', render);

render();
if (state.target) updateFree().then(render);
if (invoke) loadHistory().then(render);
