// Writes crates/zentra-app/licenses.txt, which the installer puts beside the app: every crate of the Windows
// release build with its licence and texts, the MPL-2.0 files, and the origin of fonts, sounds
// and icons. Fails for a licence that is not allowed. Run from native/: node scripts/licenses.mjs
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const native = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const ALLOWED = new Set(['MIT', 'Apache-2.0', 'MPL-2.0', '0BSD', 'BSD-2-Clause', 'BSD-3-Clause', 'BSL-1.0', 'CC0-1.0', 'ISC', 'Zlib', 'Unicode-3.0', 'Unlicense']);

/** Whether an SPDX expression can be met with allowed licences only. */
export function allowed(expression) {
  const tokens = expression.replaceAll('/', ' OR ').match(/\(|\)|[^\s()]+/g) ?? [];
  const either = () => {
    let ok = both();
    while (tokens[0] === 'OR') {
      tokens.shift();
      ok = both() || ok;
    }
    return ok;
  };
  const both = () => {
    let ok = one();
    while (tokens[0] === 'AND') {
      tokens.shift();
      ok = one() && ok;
    }
    return ok;
  };
  const one = () => {
    const token = tokens.shift();
    if (token === '(') {
      const ok = either();
      tokens.shift();
      return ok;
    }
    // "X WITH exception" only widens X.
    if (tokens[0] === 'WITH') tokens.splice(0, 2);
    return ALLOWED.has(token);
  };
  return either() && tokens.length === 0;
}

// The check checks itself.
for (const [expression, expected] of [['MIT OR GPL-3.0', true], ['MIT AND GPL-3.0', false], ['(MIT OR Apache-2.0) AND Unicode-3.0', true], ['GPL-3.0', false]]) {
  if (allowed(expression) !== expected) throw new Error(`licence check is wrong for ${expression}`);
}

const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--offline', '--format-version', '1', '--filter-platform', 'x86_64-pc-windows-msvc'], { cwd: native, maxBuffer: 1 << 28 }));
const packages = new Map(metadata.packages.map((p) => [p.id, p]));
const nodes = new Map(metadata.resolve.nodes.map((n) => [n.id, n]));
const seen = new Set();
const queue = [metadata.packages.find((p) => p.name === 'zentra-app').id];
while (queue.length) {
  const id = queue.pop();
  if (seen.has(id)) continue;
  seen.add(id);
  // Everything but development dependencies.
  for (const dep of nodes.get(id).deps) if (dep.dep_kinds.some((k) => k.kind !== 'dev')) queue.push(dep.pkg);
}
const crates = [...seen].map((id) => packages.get(id)).sort((a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version));

const refused = crates.filter((c) => !c.license || !allowed(c.license));
if (refused.length) {
  console.error('Licence not allowed:\n' + refused.map((c) => `  ${c.name} ${c.version}: ${c.license ?? 'none given'}`).join('\n'));
  process.exit(1);
}

const texts = new Map(); // text -> crates it belongs to
const lines = ['Zentra: what it is built from', '', `CRATES (${crates.length})`, ''];
for (const c of crates) {
  // Crates of others that are changed here (native/vendor) keep their licence too.
  const vendored = !c.source && c.manifest_path.replaceAll('\\', '/').includes('/vendor/');
  const own = !c.source && !vendored;
  const dir = dirname(c.manifest_path);
  const files = own ? [] : readdirSync(dir).filter((f) => /^(licen[cs]e|copying|notice|unlicense|copyright)/i.test(f) && statSync(join(dir, f)).isFile()).sort();
  for (const file of files) {
    const text = readFileSync(join(dir, file), 'utf8').replaceAll('\r\n', '\n').trim();
    texts.set(text, [...(texts.get(text) ?? []), `${c.name} ${c.version} (${file})`]);
  }
  const note = own ? ' (part of Zentra)' : vendored ? ' (changed, see its CHANGES.md)' : files.length ? '' : ' (the crate ships no licence file)';
  lines.push(`${c.name} ${c.version}: ${c.license}${note}`);
}

lines.push('', 'FILES UNDER THE MOZILLA PUBLIC LICENSE 2.0', 'https://mozilla.org/MPL/2.0/', '');
const walk = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(join(dir, e.name)) : [join(dir, e.name)]));
for (const file of crates.filter((c) => !c.source).flatMap((c) => walk(join(dirname(c.manifest_path), 'src')))) {
  const head = readFileSync(file, 'utf8').split('\n').slice(0, 6);
  if (!head.some((l) => l.includes('mozilla.org/MPL'))) continue;
  const notice = head.find((l) => l.includes('Ported from'))?.replace(/^\/\/\s*/, '').trim() ?? '';
  lines.push(`native/${relative(native, file).replaceAll('\\', '/')}: source in the Zentra source tree at this path. ${notice}`);
}
for (const c of crates.filter((c) => c.source && c.license.includes('MPL'))) {
  lines.push(`${c.name} ${c.version}: source at https://crates.io/crates/${c.name}/${c.version}`);
}

lines.push(
  '',
  'FONTS, SOUNDS AND ICONS',
  '',
  'ZentraSans, ZentraSans Tabular: Inter, SIL Open Font License 1.1 (subsets joined, family renamed, line metrics moved).',
  'ZentraMono: IBM Plex Mono, SIL Open Font License 1.1 (subsets joined, family renamed).',
  'Pointers (zentra-backend/cursors: hands, column and row resize, zoom): from Chromium, BSD-3-Clause.',
  'Interface icons (glyphs.rs): drawn for Zentra.',
  'Drawing tool icons (tool_icons.rs): drawn for Zentra.',
  'Sounds: Windows\' own. A local build may hold three clips copyright Mojang (orb, level-up, hit), which are neither in the repository nor in a public release.',
  '',
);
for (const name of ['ZentraSans-LICENSE.txt', 'ZentraMono-LICENSE.txt']) {
  const text = readFileSync(join(native, 'crates/zentra-app/assets/fonts', name), 'utf8').replaceAll('\r\n', '\n').trim();
  texts.set(text, [...(texts.get(text) ?? []), name]);
}

const pointers = readFileSync(join(native, 'crates/zentra-backend/cursors/LICENSE.txt'), 'utf8').replaceAll('\r\n', '\n').trim();
texts.set(pointers, [...(texts.get(pointers) ?? []), 'Pointers (Chromium)']);

lines.push('LICENCE TEXTS');
for (const [text, users] of texts) lines.push('', '='.repeat(60), ...users, '-'.repeat(60), text);

writeFileSync(join(native, 'crates/zentra-app/licenses.txt'), lines.join('\n') + '\n');
console.log(`${crates.length} crates, ${texts.size} licence texts`);
