// Builds the installer: licence check, release build, NSIS. Signs and publishes nothing.
// The plain build may hold sounds that must not leave this computer: publish only a `--public` one.
// Run from anywhere: node native/scripts/release.mjs [--public]   (MAKENSIS overrides the compiler's path)
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const native = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const isPublic = process.argv.includes('--public');
const { ZENTRA_PUBLIC: _, ...env } = process.env;
if (isPublic) env.ZENTRA_PUBLIC = '1';
const run = (program, args) => execFileSync(program, args, { cwd: native, stdio: 'inherit', env });

const makensis = process.env.MAKENSIS ?? join(process.env.LOCALAPPDATA ?? '', 'tauri/NSIS/makensis.exe');
if (!existsSync(makensis)) throw new Error(`makensis.exe not found at ${makensis}; set MAKENSIS`);
const version = readFileSync(join(native, 'Cargo.toml'), 'utf8').match(/^\[workspace\.package\][^[]*?^version = "(\d+\.\d+\.\d+)"/ms)?.[1];
if (!version) throw new Error('no version under [workspace.package] in Cargo.toml');

run(process.execPath, [join(native, 'scripts/licenses.mjs')]); // exits 1 for a licence that is not allowed
run('cargo', ['build', '--release', '--offline', '-p', 'zentra-app']);

const target = resolve(native, process.env.CARGO_TARGET_DIR ?? 'target');
const out = join(target, 'installer', `Zentra_${version}_x64${isPublic ? '' : '-local'}-setup.exe`);
mkdirSync(dirname(out), { recursive: true });
const define = (name, value) => `-D${name}=${value}`;
run(makensis, [
  '-V2',
  define('VERSION', version),
  define('APP', join(target, 'release/zentra-native.exe')),
  define('NOTICES', join(native, 'crates/zentra-app/licenses.txt')),
  define('ICON', resolve(native, '../src-tauri/icons/icon.ico')),
  define('OUT', out),
  join(native, 'installer/zentra.nsi'),
]);
console.log(`${out} (${(statSync(out).size / 1e6).toFixed(1)} MB)`);
