// Builds Zentra Journal and stages its server and Node runtime in `src-tauri/journal`,
// where the desktop build ships them as a resource. The journal is its own repository:
// ZENTRA_JOURNAL_DIR points at it, next to this one by default.
// The build is skipped when the journal's sources match the last staged build; set
// ZENTRA_JOURNAL_REBUILD=1 to force it.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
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

const out = join(root, 'src-tauri', 'journal');
const stampFile = join(root, 'node_modules', '.cache', 'zentra-journal.stamp');

const git = (...args) => {
    const result = spawnSync('git', ['-C', journal, ...args], { encoding: 'buffer', maxBuffer: 1 << 30 });
    return result.status === 0 ? result.stdout : null;
};

/** The journal's commit plus its uncommitted and untracked changes, or null outside git. */
const sourceStamp = () => {
    const head = git('rev-parse', 'HEAD');
    const diff = git('diff', 'HEAD', '--binary');
    const untracked = git('ls-files', '--others', '--exclude-standard', '-z');
    if (!head || !diff || !untracked) return null;
    const hash = createHash('sha256').update(head).update(diff);
    for (const file of untracked.toString().split('\0').filter(Boolean)) hash.update(file).update(readFileSync(join(journal, file)));
    // A different Node changes the staged runtime, which better-sqlite3 must match.
    return hash.update(process.version).digest('hex');
};

const stamp = sourceStamp();
const staged = existsSync(join(out, 'server', 'apps', 'web', 'server.js')) && existsSync(join(out, 'node', 'node.exe'));
if (stamp && staged && process.env.ZENTRA_JOURNAL_REBUILD !== '1' && existsSync(stampFile) && readFileSync(stampFile, 'utf8') === stamp) {
    console.log('Zentra Journal is unchanged since the last staged build; skipping it.');
    process.exit(0);
}

const run = (args, cwd) => {
    const result = spawnSync(process.execPath, args, { cwd, stdio: 'inherit' });
    if (result.status !== 0) process.exit(result.status ?? 1);
};
run([next, 'build'], web);
run([join(journal, 'scripts', 'stage-server.mjs'), out], journal);
if (stamp) {
    mkdirSync(dirname(stampFile), { recursive: true });
    writeFileSync(stampFile, stamp);
}
