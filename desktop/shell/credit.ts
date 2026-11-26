import { registerRendererDefaults } from '../../src';
import { ATTRIBUTION_URL } from '../../src/renderers/native/chrome/AttributionMark';

// The app credits Vela in each bottom bar instead of on the charts. The NOTICE lets the in-chart
// mark go only when the name "Vela" and a link to the project show on the same screen, and every
// chart sits above its workspace's bottom bar.

/** Take the mark off every chart this window builds. Call before the first workspace: a
 *  workspace reads it when it is built. */
export function hideChartMark(): void {
    registerRendererDefaults({ attribution: false });
}

/** The Vela credit in `root`'s bottom bar, left of its clock. */
export function installCredit(root: HTMLElement): void {
    // shortcut: the bottom bar has no slot for host content, so the credit follows its spacer; add a slot if another host needs one.
    const bar = root.querySelector<HTMLElement>(':scope > .vela-widget-bottombar');
    if (!bar) return;
    const doc = root.ownerDocument;
    const link = doc.createElement('a');
    link.className = 'vd-credit';
    link.href = ATTRIBUTION_URL;
    link.target = '_blank';
    link.rel = 'noopener';
    link.title = 'Charting by Vela';
    const tm = doc.createElement('span');
    tm.textContent = '™';
    link.append('Vela', tm);
    const spacer = bar.querySelector(':scope > .vela-bb-spacer');
    if (spacer) spacer.after(link);
    else bar.append(link);
}
