import { registerRendererDefaults } from '../../src';
import { ATTRIBUTION_URL } from '../../src/renderers/native/chrome/AttributionMark';

// The app credits Vela in the corner of every chart where the price axis meets the time axis,
// in place of the mark on the plot. The NOTICE lets a product restyle and reposition the
// attribution as long as the name "Vela" and a link to the project show on screen with the chart.

const CREDIT_HTML = `<a class="vd-credit" href="${ATTRIBUTION_URL}" target="_blank" rel="noopener" title="Charting by Vela">Vela<span>™</span></a>`;

/** Swap the mark for the corner credit on every chart this window builds. Call before the first
 *  workspace: a workspace reads it when it is built. The theme's stylesheet puts it in the corner. */
export function installChartCredit(): void {
    registerRendererDefaults({ attribution: CREDIT_HTML });
}
