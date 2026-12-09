#!/usr/bin/env node
/* Android Rescue - Projektprüfung in einem Rutsch.
   Aufruf (aus dem Ordner programm):   node scripts/check.mjs
   Nur das schnelle Zeug:              node scripts/check.mjs --fast   (ohne cargo check)
   Rückgabe: 0 = alles grün, 1 = mindestens ein Fehler. */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { spawnSync } from 'node:child_process';

const PROG = path.resolve(import.meta.dirname, '..');      // .../programm
const REPO = path.resolve(PROG, '..');                    // Projektwurzel
const SRC = path.join(PROG, 'src');
const FAST = process.argv.includes('--fast');
const results = [];

function ok(name, note = '') { results.push({ level: 'OK', name, note }); }
function fail(name, note = '') { results.push({ level: 'FAIL', name, note }); }
function warn(name, note = '') { results.push({ level: 'WARN', name, note }); }

function run(cmd, args, cwd) {
  const r = spawnSync(cmd, args, { cwd, encoding: 'utf8', shell: false });
  return { code: r.status, out: (r.stdout || '') + (r.stderr || '') };
}

/* ---- 1. JavaScript-Syntax (node --check) ---- */
const jsFiles = fs.readdirSync(path.join(SRC, 'js')).filter((f) => f.endsWith('.js')).sort();
for (const f of jsFiles) {
  const r = run(process.execPath, ['--check', path.join(SRC, 'js', f)], PROG);
  if (r.code === 0) ok(`node --check src/js/${f}`);
  else fail(`node --check src/js/${f}`, r.out.trim().split('\n').slice(0, 3).join(' | '));
}

/* ---- 2. i18n: gleiche Schlüssel in Deutsch und Englisch ---- */
let I18N = null;
try {
  const src = fs.readFileSync(path.join(SRC, 'js', 'i18n.js'), 'utf8');
  I18N = new Function(`${src}\nreturn I18N;`)();
} catch (e) {
  fail('i18n.js lesbar', String(e.message || e));
}

if (I18N) {
  const de = Object.keys(I18N.de || {});
  const en = Object.keys(I18N.en || {});
  const missingEn = de.filter((k) => !(k in (I18N.en || {})));
  const missingDe = en.filter((k) => !(k in (I18N.de || {})));
  if (!missingEn.length && !missingDe.length) {
    ok('i18n symmetrisch', `${de.length} Schlüssel je Sprache`);
  } else {
    if (missingEn.length) fail('i18n: fehlt in Englisch', missingEn.join(', '));
    if (missingDe.length) fail('i18n: fehlt in Deutsch', missingDe.join(', '));
  }

  /* Schlüssel, die nirgends als Text vorkommen. Dynamisch gebaute Schlüssel
     (z. B. 'as' + i + 't') stehen in erlaubt und gelten nicht als unbenutzt. */
  const erlaubt = [/^as\d+[td]$/];
  const quellen = [path.join(SRC, 'js', 'app.js'), path.join(SRC, 'index.html')]
    .filter((q) => fs.existsSync(q))
    .map((q) => fs.readFileSync(q, 'utf8'))
    .join('\n');
  const benutzt = (k) => quellen.includes(`'${k}'`) || quellen.includes(`"${k}"`) || quellen.includes('`' + k + '`');
  const unbenutzt = de.filter((k) => !benutzt(k) && !erlaubt.some((re) => re.test(k)));
  if (unbenutzt.length) warn('i18n: nirgends benutzt', unbenutzt.join(', '));
  else ok('i18n: alle Schlüssel werden benutzt');
}

/* ---- 3. Rust (cargo check) ---- */
if (FAST) {
  warn('cargo check', 'übersprungen (--fast)');
} else {
  const r = run('cargo', ['check', '--offline'], path.join(PROG, 'src-tauri'));
  if (r.code === 0) ok('cargo check --offline');
  else fail('cargo check --offline', r.out.trim().split('\n').filter((l) => /error|warning: unused/.test(l)).slice(0, 5).join(' | ') || 'Exitcode ' + r.code);
}

/* ---- 4. PowerShell-Skripte in main.rs (nur Windows) ---- */
function psTokenize(file) {
  const ps = `param([string]$Path)
$errs = $null
[void][System.Management.Automation.PSParser]::Tokenize([System.IO.File]::ReadAllText($Path), [ref]$errs)
if ($errs.Count -gt 0) {
  $errs | ForEach-Object { Write-Output ($_.Message + ' @ line ' + $_.Token.StartLine) }
  exit 1
}
exit 0`;
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ar-ps-'));
  try {
    const parser = path.join(dir, 'parse.ps1');
    fs.writeFileSync(parser, ps, 'utf8');
    return run('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', parser, '-Path', file], dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

if (process.platform !== 'win32') {
  warn('PowerShell-Skripte', 'übersprungen (kein Windows)');
} else {
  const mainRs = path.join(PROG, 'src-tauri', 'src', 'main.rs');
  const rs = fs.existsSync(mainRs) ? fs.readFileSync(mainRs, 'utf8') : '';
  const blocks = [...rs.matchAll(/r#"([\s\S]*?)"#/g)].map((m) => m[1]);
  if (!blocks.length) warn('PowerShell-Skripte', 'keine r#"..."#-Blöcke gefunden');
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'ar-check-'));
  try {
    let bad = 0;
    blocks.forEach((block, i) => {
      // {{ und }} sind Rust-Format-Escapes, {name} sind Platzhalter für Pfade.
      const script = block.replace(/\{\{/g, '{').replace(/\}\}/g, '}').replace(/\{[A-Za-z_]\w*\}/g, 'C:\\dummy\\pfad');
      const file = path.join(dir, `block-${i + 1}.ps1`);
      fs.writeFileSync(file, script, 'utf8');
      const r = psTokenize(file);
      if (r.code !== 0) { bad++; fail(`PowerShell-Block ${i + 1}`, r.out.trim().split('\n').slice(0, 2).join(' | ')); }
    });
    if (!bad) ok('PowerShell-Skripte in main.rs', `${blocks.length} Block/Blöcke ohne Parse-Fehler`);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/* ---- 5. Testliste: wie viel noch offen ist ---- */
const liste = path.join(REPO, 'infos', 'testliste.txt');
if (fs.existsSync(liste)) {
  const t = fs.readFileSync(liste, 'utf8');
  const offen = (t.match(/\[ \]/g) || []).length;
  const fertig = (t.match(/\[x\]/gi) || []).length;
  ok('Testliste', `${offen} offen, ${fertig} abgehakt`);
}

/* ---- Ausgabe ---- */
let fehler = 0, warnungen = 0;
for (const r of results) {
  if (r.level === 'FAIL') fehler++;
  if (r.level === 'WARN') warnungen++;
  console.log(`${r.level === 'OK' ? 'OK  ' : r.level === 'WARN' ? 'WARN' : 'FAIL'}  ${r.name}${r.note ? '  (' + r.note + ')' : ''}`);
}
console.log(`\n${results.length - fehler - warnungen} ok, ${warnungen} Hinweis(e), ${fehler} Fehler`);
process.exit(fehler ? 1 : 0);
