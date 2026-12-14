import { createButton } from '@luxalgo/vela-ui/button';
import { attrs, el } from '../lib/dom';
import { money } from '../lib/format';
import type { DayNote, JournalTrade, Shot, TradeNote } from './model';
import type { JournalStore } from './store';

// What every page of the journal shares: its look, number formats, small building blocks, and
// the context a page reads the journal through.

export const STYLE = `
.vela-panel-body:has(> .zj) { padding:0; overflow:hidden; }
/* In a side panel the journal sits on the panel's own surface, with its cards raised off it. */
.vela-panel-body > .zj { background:transparent; --zj-card:var(--vela-surface); }
.zj {
  --zj-card: color-mix(in srgb, var(--vela-fg) 3.5%, var(--vela-surface));
  --zj-line: var(--vela-border);
  --zj-profit: var(--vela-profit, var(--vela-up));
  --zj-loss: var(--vela-loss, var(--vela-down));
  --zj-track: color-mix(in srgb, var(--vela-fg) 10%, transparent);
  --zj-serif: ui-serif, Georgia, 'Times New Roman', serif;
  container-type: inline-size;
  display:flex; flex-direction:column; height:100%; min-height:0;
  /* The system face, narrower and lighter at 600 than the chart's, keeps large figures quiet. */
  font:13px/1.5 system-ui, -apple-system, 'Segoe UI', sans-serif; color:var(--vela-fg); background:var(--vela-surface);
  font-variant-numeric: tabular-nums;
}
.zj-sync { display:flex; align-items:baseline; gap:8px; min-width:0; font-size:12px; color:var(--vela-fg-muted); white-space:nowrap; }
.zj-who { color:var(--vela-fg); font-weight:500; overflow:hidden; text-overflow:ellipsis; }
.zj-status { overflow:hidden; text-overflow:ellipsis; }
.zj-top { display:flex; align-items:center; gap:16px; padding:14px 22px 2px; flex-wrap:wrap; }
.zj-grow { flex:1; }
.zj [data-slot=data-table-row][data-selected] { background:color-mix(in srgb, var(--vela-accent) 14%, transparent); }
.zj-brand { font-size:19px; font-weight:600; color:var(--vela-fg-bright); letter-spacing:-.01em; }
.zj-brand em, .zj-serif { font-family:var(--zj-serif); font-style:italic; font-weight:400; }
.zj-page { flex:1; min-height:0; overflow:auto; padding:14px 22px 28px; }
.zj-page:where(:not([hidden])) { display:flex; flex-direction:column; gap:16px; }
.zj-cols { display:grid; grid-template-columns:minmax(0, 1fr) 300px; gap:16px; align-items:start; }
.zj-main, .zj-rail { display:flex; flex-direction:column; gap:16px; min-width:0; }
.zj-card { background:var(--zj-card); border:1px solid var(--zj-line); border-radius:14px; padding:16px 18px; flex-direction:column; gap:12px; min-width:0; }
.zj-card:where(:not([hidden])) { display:flex; }
.zj-label { margin:0; font-size:11px; font-weight:600; letter-spacing:.09em; text-transform:uppercase; color:var(--vela-fg-muted); display:flex; align-items:center; gap:8px; min-height:22px; }
.zj-label > span:first-child { flex:1; }
.zj-section { margin:8px 2px -6px; }
.zj-hero { display:grid; grid-template-columns:minmax(220px, .85fr) 1.6fr; gap:28px; align-items:center; padding:22px 26px; }
.zj-big { font-size:46px; font-weight:600; letter-spacing:-.025em; line-height:1.05; margin:6px 0 10px; }
.zj-big small { font-size:1em; opacity:.55; }
.zj-sub { color:var(--vela-fg-muted); font-size:12.5px; }
.zj-hero .zj-sub { display:flex; flex-direction:column; gap:2px; }
.zj-hero-chart { height:170px; min-width:0; }
.zj-tiles { display:grid; grid-template-columns:repeat(auto-fill, minmax(168px, 1fr)); gap:12px; }
.zj-tile { gap:6px; padding:14px 16px; text-align:left; font:inherit; color:inherit; }
button.zj-tile { cursor:pointer; transition:border-color .15s; }
button.zj-tile:hover { border-color:var(--vela-border-strong, var(--vela-fg-faint)); }
.zj-tile-v { font-size:26px; font-weight:600; letter-spacing:-.015em; color:var(--vela-fg-bright); line-height:1.15; }
.zj-tile-s { font-size:12px; color:var(--vela-fg-muted); }
.zj-profit { color:var(--zj-profit) !important; }
.zj-loss { color:var(--zj-loss) !important; }
.zj-accent { color:var(--vela-accent) !important; }
.zj-meter { height:4px; border-radius:2px; background:var(--zj-track); overflow:hidden; }
.zj-meter > i { display:block; height:100%; border-radius:inherit; background:var(--vela-accent); }
.zj-meter[data-tone=profit] > i { background:var(--zj-profit); }
.zj-meter[data-tone=loss] > i { background:var(--zj-loss); }
.zj-scale { display:flex; flex-direction:column; gap:4px; margin-top:2px; }
.zj-scale i { display:block; height:4px; border-radius:2px; }
.zj-pair-charts { display:grid; grid-template-columns:repeat(2, minmax(0, 1fr)); gap:16px; }
.zj-chart { height:200px; min-width:0; }
.zj-chart-sm { height:120px; min-width:0; }
.zj-empty { color:var(--vela-fg-muted); padding:40px 24px; text-align:center; }
.zj-empty h2 { margin:0 0 6px; font-size:20px; font-weight:500; color:var(--vela-fg-bright); }
.zj-hint { font-size:12px; color:var(--vela-fg-muted); }
.zj-row { display:flex; justify-content:space-between; align-items:baseline; gap:10px; font-size:12.5px; }
.zj-row > :first-child { color:var(--vela-fg-muted); }
.zj-row b { font-weight:600; color:var(--vela-fg-bright); }
.zj-rows { display:flex; flex-direction:column; gap:8px; }
.zj-today { display:flex; justify-content:space-between; align-items:baseline; font-size:18px; font-weight:600; color:var(--vela-fg-bright); }
.zj-list { display:flex; flex-direction:column; margin:0 -8px; }
.zj-list button { display:grid; grid-template-columns:1fr auto; gap:0 10px; font:inherit; color:inherit; background:none; border:0; border-top:1px solid var(--zj-line); padding:9px 8px; cursor:pointer; text-align:left; }
.zj-list button:first-child { border-top:0; }
.zj-list button:hover { background:var(--vela-hover); border-radius:8px; }
.zj-list button:focus-visible { outline:none; box-shadow:0 0 0 2px var(--vela-focus); border-radius:8px; }
.zj-list b { font-weight:600; color:var(--vela-fg-bright); }
.zj-list small { grid-column:1; font-size:11.5px; color:var(--vela-fg-muted); }
.zj-list button > span:nth-child(2) { grid-row:1 / 3; grid-column:2; align-self:center; font-weight:600; }
.zj-form { display:grid; grid-template-columns:repeat(2, minmax(0, 1fr)); gap:10px; align-items:end; }
.zj-field { display:flex; flex-direction:column; gap:6px; font-size:12px; color:var(--vela-fg-muted); min-width:0; }
/* An empty growing box still shows its whole placeholder: three lines and the padding. */
.zj [data-slot=text-area-input] { min-height:calc(3lh + 18px); }
.zj-pair { display:grid; grid-template-columns:1fr 1fr; gap:10px; }
.zj-actions { display:flex; gap:8px; flex-wrap:wrap; }
.zj-toolbar { display:flex; align-items:center; gap:8px; flex-wrap:wrap; }
.zj-toolbar [data-slot=input] { width:220px; }
.zj-toolbar .zj-count { margin-left:auto; color:var(--vela-fg-muted); font-size:12px; }
.zj-page:has(> .zj-split) { overflow:hidden; }
.zj-split { flex:1; min-height:0; display:flex; gap:16px; }
.zj-table { flex:1; min-width:0; min-height:0; padding:6px 4px; }
.zj-detail { width:360px; flex:none; overflow:auto; }
.zj-detail:where(:not([hidden])) { display:flex; }
.zj-title { display:flex; align-items:baseline; gap:10px; }
.zj-title strong { font-size:20px; font-weight:600; color:var(--vela-fg-bright); letter-spacing:-.01em; }
.zj-title b { margin-left:auto; font-size:20px; font-weight:600; }
.zj-tag { font-size:11px; font-weight:600; padding:1px 8px; border-radius:999px; background:var(--zj-track); color:var(--vela-fg); }
.zj-facts { display:grid; grid-template-columns:auto 1fr auto 1fr; gap:6px 12px; margin:0; font-size:12px; }
.zj-facts dt { color:var(--vela-fg-muted); }
.zj-facts dd { margin:0; color:var(--vela-fg-bright); }
.zj-stars { display:flex; align-items:center; gap:2px; }
.zj-stars button { font-size:18px; line-height:1; color:var(--vela-fg-muted); background:none; border:0; padding:0 1px; cursor:pointer; }
.zj-stars button[aria-pressed=true] { color:var(--vela-accent); }
.zj-execs { display:grid; grid-template-columns:auto auto 1fr auto; gap:4px 12px; font-size:12px; }
.zj-execs span:nth-child(4n+3), .zj-execs span:nth-child(4n) { text-align:right; }
.zj-shots { display:flex; flex-wrap:wrap; gap:8px; align-items:center; outline:none; border-radius:8px; }
.zj-shots[data-drop] { outline:1px dashed var(--vela-accent); outline-offset:4px; }
.zj-shot { position:relative; width:96px; height:64px; border:1px solid var(--zj-line); border-radius:8px; overflow:hidden; background:var(--vela-bg); cursor:zoom-in; padding:0; }
.zj-shot img { width:100%; height:100%; object-fit:cover; display:block; }
.zj-shot-x { position:absolute; top:3px; right:3px; width:18px; height:18px; border:0; border-radius:50%; background:rgba(0,0,0,.6); color:#fff; font-size:12px; line-height:18px; cursor:pointer; padding:0; }
.zj-viewer { position:fixed; inset:0; z-index:1000; background:rgba(0,0,0,.82); display:flex; align-items:center; justify-content:center; cursor:zoom-out; }
.zj-viewer img { max-width:94vw; max-height:94vh; border-radius:8px; }
.zj-cal { display:grid; grid-template-columns:minmax(0, 1fr) 340px; gap:16px; align-items:start; }
.zj-month { display:flex; align-items:center; gap:8px; }
.zj-month strong { flex:1; font-size:18px; font-weight:600; color:var(--vela-fg-bright); }
.zj-chips { display:flex; flex-wrap:wrap; gap:8px 26px; }
.zj-chip { display:flex; flex-direction:column; }
.zj-chip span { font-size:11px; letter-spacing:.06em; text-transform:uppercase; color:var(--vela-fg-muted); }
.zj-chip b { font-size:16px; font-weight:600; color:var(--vela-fg-bright); }
.zj-weeks { display:grid; grid-template-columns:repeat(auto-fill, minmax(120px, 1fr)); gap:8px; }
.zj-week { border:1px solid var(--zj-line); border-radius:10px; padding:8px 10px; display:flex; flex-direction:column; font-size:12px; }
.zj-week span { color:var(--vela-fg-muted); }
.zj-week b { font-size:14px; font-weight:600; }
/* Columns, each card under the one before: tables of any length pack without holes. */
.zj-reports { columns:340px; column-gap:16px; }
.zj-reports > .zj-card { break-inside:avoid; margin-bottom:16px; }
.zj-act {
  --zj-act-0: color-mix(in srgb, var(--vela-fg) 8%, transparent);
  --zj-act-1: color-mix(in srgb, var(--vela-accent) 30%, var(--zj-card));
  --zj-act-2: color-mix(in srgb, var(--vela-accent) 54%, var(--zj-card));
  --zj-act-3: color-mix(in srgb, var(--vela-accent) 78%, var(--zj-card));
  --zj-act-4: var(--vela-accent);
}
.zj-act .zj-label { flex-wrap:wrap; row-gap:2px; }
.zj-act-meta { font-size:12px; font-weight:400; letter-spacing:0; text-transform:none; color:var(--vela-fg-muted); min-width:0; overflow-wrap:anywhere; }
.zj-act-wrap { overflow-x:auto; padding-bottom:2px; }
.zj-act-board { display:grid; grid-template-columns:auto minmax(0, 1fr); grid-template-rows:auto auto; gap:6px 8px; min-width:640px; }
.zj-act-months { display:grid; grid-template-columns:repeat(var(--zj-act-cols, 53), minmax(0, 1fr)); gap:3px; font-size:11px; color:var(--vela-fg-muted); line-height:1.2; }
.zj-act-months > span { white-space:nowrap; overflow:visible; }
.zj-act-days { display:grid; grid-template-rows:repeat(7, 1fr); gap:3px; font-size:11px; color:var(--vela-fg-muted); line-height:1; align-items:center; }
.zj-act-days > span:nth-child(1) { grid-row:1; }
.zj-act-days > span:nth-child(2) { grid-row:3; }
.zj-act-days > span:nth-child(3) { grid-row:5; }
.zj-act-cells { display:grid; grid-template-columns:repeat(var(--zj-act-cols, 53), minmax(0, 1fr)); grid-template-rows:repeat(7, 1fr); gap:3px; }
.zj-act-cell { display:block; aspect-ratio:1; border-radius:3px; background:var(--zj-act-0); transition:transform .1s ease; }
.zj-act-cell:hover { transform:scale(1.18); }
.zj-act-foot { display:flex; align-items:center; justify-content:flex-end; gap:4px; font-size:11px; color:var(--vela-fg-muted); }
.zj-act-swatch { display:inline-block; width:11px; height:11px; border-radius:3px; background:var(--zj-act-0); }
.zj-act [data-level='1'] { background:var(--zj-act-1); }
.zj-act [data-level='2'] { background:var(--zj-act-2); }
.zj-act [data-level='3'] { background:var(--zj-act-3); }
.zj-act [data-level='4'] { background:var(--zj-act-4); }
@container (max-width: 1040px) { .zj-cols, .zj-cal { grid-template-columns:minmax(0, 1fr); } }
@container (max-width: 760px) {
  .zj-hero, .zj-pair-charts { grid-template-columns:minmax(0, 1fr); }
  .zj-split { flex-direction:column; overflow:auto; }
  .zj-detail { width:auto; }
}
`;

/** What a page reads the journal through and asks the shell to do. */
export interface JournalCtx {
    store: JournalStore;
    /** Where overlays (the picture viewer) go, inside the themed panel. */
    root: HTMLElement;
    account(): string;
    currency(): string;
    /** The account's closed trades, newest first. */
    trades(): JournalTrade[];
    /** Show a trade on the Trades page; `review` lists only trades not yet reviewed. */
    openTrade(key: string | null, review?: boolean): void;
    showOnChart(t: JournalTrade): void;
    updateTrade(key: string, change: (n: TradeNote) => void): void;
    updateDay(day: string, change: (n: DayNote) => void): void;
}

export interface JournalPage {
    el: HTMLElement;
    render(): void;
    destroy(): void;
}

export const signed = (n: number): string => `${n > 0 ? '+' : n < 0 ? '−' : ''}${money(Math.abs(n))}`;
export const toneClass = (n: number): string => (n > 0 ? 'zj-profit' : n < 0 ? 'zj-loss' : '');
export const tone = (n: number): 'profit' | 'loss' | 'muted' => (n > 0 ? 'profit' : n < 0 ? 'loss' : 'muted');
export const price = (n: number | null): string => (n === null ? '—' : n.toLocaleString('en-US', { maximumFractionDigits: 5 }));
export const ratio = (n: number | null, digits = 2): string => (n === null ? '—' : n.toFixed(digits));
/** An R multiple with a true minus sign; `unit` adds the R. */
export const rr = (n: number | null, unit = true): string => (n === null ? '—' : `${n < 0 ? '−' : ''}${Math.abs(n).toFixed(2)}${unit ? 'R' : ''}`);
export const pct = (n: number | null): string => (n === null ? '—' : `${(n * 100).toFixed(1)}%`);
export const when = (t: number): string => new Date(t).toLocaleString('en-GB', { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' });
export const clock = (t: number): string => new Date(t).toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
export const longDay = (day: string): string => new Date(`${day}T12:00:00`).toLocaleDateString('en-GB', { weekday: 'long', day: 'numeric', month: 'long' });
export const shortDay = (day: string): string => new Date(`${day}T12:00:00`).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
export const sideLabel = (t: JournalTrade): string => (t.direction === 'long' ? 'Long' : 'Short');

export function duration(ms: number | null): string {
    if (ms === null) return '—';
    const m = Math.round(ms / 60_000);
    if (m < 60) return `${m} min`;
    const h = Math.floor(m / 60);
    return h < 24 ? `${h} h ${m % 60} min` : `${Math.floor(h / 24)} d ${h % 24} h`;
}

/** A signed amount with its cents faded, as the large figures show it. */
export function bigMoney(n: number): HTMLElement {
    const [whole, cents] = signed(n).split('.');
    return el('div', `zj-big ${toneClass(n)}`, whole!, el('small', '', `.${cents ?? '00'}`));
}

export const label = (text: string, ...extra: Array<Node | string>): HTMLElement => el('h3', 'zj-label', el('span', '', text), ...extra);
export const card = (cls: string, ...children: Array<Node | string>): HTMLElement => el('section', `zj-card ${cls}`.trim(), ...children);

/** A thin bar filled to `share` (0..1). */
export function meter(share: number, t: 'profit' | 'loss' | 'accent' = 'accent'): HTMLElement {
    const fill = el('i');
    fill.style.width = `${(Math.min(1, Math.max(0, share)) * 100).toFixed(1)}%`;
    return attrs(el('div', 'zj-meter', fill), { 'data-tone': t });
}

/** Pictures: add from a file, paste or drop one in, open one large, remove one. */
export function shotsEditor(ctx: JournalCtx, get: () => Shot[] | undefined, set: (shots: Shot[]) => void): HTMLElement {
    const { store } = ctx;
    const box = attrs(el('div', { className: 'zj-shots', tabIndex: 0 }), { 'aria-label': 'Pictures: paste or drop an image here' });
    const file = el('input', { type: 'file', accept: 'image/*', multiple: true, hidden: true });
    const add = createButton({ text: 'Add picture', variant: 'outline', size: 'xs', onClick: () => file.click() });
    const addFiles = async (files: Iterable<File>): Promise<void> => {
        for (const f of files) {
            if (!f.type.startsWith('image/')) continue;
            try {
                set([...(get() ?? []), await store.saveShot(f)]);
            } catch (error) {
                console.error('The picture could not be saved:', error);
            }
        }
        paint();
    };
    const paint = (): void => {
        const thumbs = (get() ?? []).map((shot) => {
            const img = el('img', { alt: shot.name });
            void store.shotUrl(shot.file).then((url) => (img.src = url));
            const open = attrs(el('button', { type: 'button', className: 'zj-shot', title: shot.name }, img), { 'aria-label': `Open ${shot.name}` });
            open.addEventListener('click', () => {
                const viewer = el('div', 'zj-viewer', el('img', { src: img.src, alt: shot.name }));
                const close = (): void => {
                    viewer.remove();
                    removeEventListener('keydown', onKey, true);
                };
                const onKey = (e: KeyboardEvent): void => {
                    if (e.key === 'Escape') close();
                };
                viewer.addEventListener('click', close);
                addEventListener('keydown', onKey, true);
                ctx.root.append(viewer);
            });
            const remove = attrs(el('button', { type: 'button', className: 'zj-shot-x', textContent: '×' }), { 'aria-label': `Remove ${shot.name}` });
            remove.addEventListener('click', (e) => {
                e.stopPropagation();
                set((get() ?? []).filter((s) => s.file !== shot.file));
                store.removeShot(shot.file);
                paint();
            });
            open.append(remove);
            return open;
        });
        box.replaceChildren(...thumbs, add.el, file, el('span', 'zj-hint', 'or paste / drop an image'));
    };
    file.addEventListener('change', () => void addFiles(file.files ?? []).then(() => (file.value = '')));
    box.addEventListener('paste', (e) => void addFiles([...(e.clipboardData?.files ?? [])]));
    box.addEventListener('dragover', (e) => {
        e.preventDefault();
        box.dataset.drop = '';
    });
    box.addEventListener('dragleave', () => delete box.dataset.drop);
    box.addEventListener('drop', (e) => {
        e.preventDefault();
        delete box.dataset.drop;
        void addFiles([...(e.dataTransfer?.files ?? [])]);
    });
    paint();
    return box;
}
