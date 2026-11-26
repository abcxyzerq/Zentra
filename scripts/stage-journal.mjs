// Builds Zentra Journal and stages its server and Node runtime in `src-tauri/journal`,
// where the desktop build ships them as a resource. The journal is its own repository:
// ZENTRA_JOURNAL_DIR points at it, next to this one by default.
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const journal = resolve(process.env.ZENTRA_JOURNAL_DIR ?? join(root, '..', 'Journal', 'trade-journal'));
const web = join(journal, 'apps', 'web');
const next = join(web, 'node_modules', 'next', 'dist', 'bin', 'next');
if (!existsSync(next)) {
    console.error(`Zentra Journal was not found at ${journal}. Set ZENTRA_JOURNAL_DIR to its folder and install its dependencies.`);
    process.exit(1);
}

const run = (args, cwd) => {
    const result = spawnSync(process.execPath, args, { cwd, stdio: 'inherit' });
    if (result.status !== 0) process.exit(result.status ?? 1);
};
run([next, 'build'], web);
run([join(journal, 'scripts', 'stage-server.mjs'), join(root, 'src-tauri', 'journal')], journal);
