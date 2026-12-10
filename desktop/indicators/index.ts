import { registerNativeIndicator, inputDeltas, type InputValue, type InputSchema } from '../../src/plugin';
import type { WorkspaceStorage } from '../../src/workspace';
import { killzonesDescriptor, killzoneInputs, KILLZONES_TYPE } from './killzones';
import { htfCandlesDescriptor, htfInputs, HTF_CANDLES_TYPE } from './htf-candles';
import { smtDescriptor } from './smt';
import { macrosDescriptor, registerMacrosLayer } from './macros';
import { volumeProfileDescriptor, registerVolumeProfileLayer } from './volume-profile';
import { sessionLevelsDescriptor, sessionLevelInputs, SESSION_LEVELS_TYPE } from './session-levels';
import { cisdDescriptor, cisdInputs, CISD_TYPE } from './cisd';
import { openingGapsDescriptor, openingGapInputs, OPENING_GAPS_TYPE, SHOW_KEY } from './opening-gaps';
import { normalizeTimeframe } from './shared';

/**
 * The desktop's own indicators, computed natively so they follow every tick: the killzones, the macros,
 * the higher-timeframe candles, the SMT divergences, the session volume profile, the session levels,
 * the CISD and the opening gaps. `alert` hears a broken level or a formed CISD on a live chart.
 */
export function registerDesktopIndicators(alert?: (text: string) => void): void {
    registerNativeIndicator(killzonesDescriptor(alert));
    registerNativeIndicator(htfCandlesDescriptor());
    registerNativeIndicator(smtDescriptor());
    registerNativeIndicator(macrosDescriptor());
    registerMacrosLayer();
    registerNativeIndicator(volumeProfileDescriptor());
    registerVolumeProfileLayer();
    registerNativeIndicator(sessionLevelsDescriptor(alert));
    registerNativeIndicator(cisdDescriptor(alert));
    registerNativeIndicator(openingGapsDescriptor());
}

/** The script these indicators came out of, by its name in the indicator list. */
const SCRIPT = 'indexlibraryy';
/** Marks a saved workspace whose charts were given the first two indicators, so removing them sticks. */
const MIGRATED = 'desktop.sessionIndicators';
/** The rest of the script, which took its place on the chart when the Pine engine left. */
const REST = [SESSION_LEVELS_TYPE, CISD_TYPE, OPENING_GAPS_TYPE];
/** Inputs the script keyed by their title, as the opening gaps key them. */
const GAP_TITLES: Record<string, string> = { NWOG: SHOW_KEY.NWOG, 'NDOG ETH': SHOW_KEY.NDOG, 'NDOG RTH': SHOW_KEY.NDOGrth, 'Event Horizon': 'eh_show' };
const SCHEMA: Record<string, () => InputSchema[]> = {
    [KILLZONES_TYPE]: killzoneInputs,
    [HTF_CANDLES_TYPE]: htfInputs,
    [SESSION_LEVELS_TYPE]: sessionLevelInputs,
    [CISD_TYPE]: cisdInputs,
    [OPENING_GAPS_TYPE]: openingGapInputs,
};

/** Inputs the script keyed by their title (trimmed), as the higher-timeframe candles key them. */
const HTF_TITLES: Record<string, string> = {
    ...Object.fromEntries([1, 2, 3, 4, 5, 6].map((n) => [`HTF ${n}`, `htf${n}_show`])),
    'Limit to next HTFs only': 'max_sets',
    'Custom daily candle open': 'use_custom_daily',
    Body: 'bull_body',
    Borders: 'bull_border',
    Wick: 'bull_wick',
    'padding from current candles': 'offset',
    'space between candles': 'buffer',
    'space between Higher Timeframes': 'htf_buffer',
    'Candle Width': 'width',
    'HTF Label': 'htf_label_show',
    'Label Positions': 'label_position',
    'Label Alignment': 'label_alignment',
    'Remaining time': 'htf_timer_show',
    'Interval Value': 'daily_name',
    'Fair Value Gap': 'fvg_show',
    'Volume Imbalance': 'vi_show',
    'Trace lines': 'trace_show',
    Open: 'trace_o_color',
    Close: 'trace_c_color',
    High: 'trace_h_color',
    Low: 'trace_l_color',
    'Anchor to': 'trace_anchor',
    'Price Label': 'label_show',
};

const htfKey = (key: string): string => {
    const max = /^i_htf(\d)_settings_max_display$/.exec(key);
    if (max) return `htf${max[1]}_max`;
    if (key.startsWith('i_settings_')) return key.slice('i_settings_'.length);
    // Other sections of the script have inputs of their own under names like `buffer`.
    return HTF_TITLES[key.trim()] ?? (/^htf_[1-6]$/.test(key) ? key : '');
};

/** The script's saved settings as the native indicator's own deltas. */
function carried(type: string, inputs: Record<string, unknown> | undefined): Record<string, InputValue> | undefined {
    const schema = SCHEMA[type]!();
    const known = new Set(schema.map((i) => i.key));
    const values: Record<string, InputValue> = {};
    for (const [key, value] of Object.entries(inputs ?? {})) {
        const k = type === HTF_CANDLES_TYPE ? htfKey(key) : type === OPENING_GAPS_TYPE ? (GAP_TITLES[key.trim()] ?? key) : key;
        if (!known.has(k) || !['string', 'number', 'boolean'].includes(typeof value)) continue;
        values[k] = /^htf_\d$/.test(k) ? normalizeTimeframe(String(value)) : (value as InputValue);
    }
    return inputDeltas(schema, values);
}

/**
 * Give every saved chart that runs the script the native indicators that replaced it, with the
 * settings and visibility it had, and take the script off: the Pine engine that ran it is gone. The
 * killzones and higher-timeframe candles left it first, so a workspace that already got them once
 * does not get them again.
 */
export async function addSessionIndicators(storage: WorkspaceStorage, key: string): Promise<void> {
    const raw = await storage.get(key);
    if (!raw?.includes(SCRIPT)) return;
    let doc: unknown;
    try {
        doc = JSON.parse(raw);
    } catch {
        return;
    }
    let changed = false;
    const isScript = (e: unknown) => (typeof e === 'string' ? e : (e as { name?: unknown } | null)?.name) === SCRIPT;
    const migrate = (state: unknown): void => {
        const o = state as { charts?: unknown; ext?: Record<string, unknown> } | null;
        if (!o || typeof o !== 'object' || !Array.isArray(o.charts)) return;
        const first = !o.ext?.[MIGRATED];
        for (const chart of o.charts as Array<{ indicators?: { manifest?: unknown; natives?: unknown } } | null>) {
            const ind = chart?.indicators;
            if (!ind || !Array.isArray(ind.manifest)) continue;
            const entry = (ind.manifest as unknown[]).find(isScript) as string | { inputs?: Record<string, unknown>; hidden?: boolean } | undefined;
            if (!entry) continue;
            const natives: unknown[] = Array.isArray(ind.natives) ? ind.natives : [];
            for (const type of [...(first ? [KILLZONES_TYPE, HTF_CANDLES_TYPE] : []), ...REST]) {
                if (natives.some((n) => (typeof n === 'string' ? n : (n as { type?: unknown } | null)?.type) === type)) continue;
                const inputs = typeof entry === 'object' ? carried(type, entry.inputs) : undefined;
                const hidden = typeof entry === 'object' && entry.hidden === true;
                natives.push(inputs || hidden ? { type, ...(inputs ? { inputs } : {}), ...(hidden ? { hidden } : {}) } : type);
            }
            ind.natives = natives;
            ind.manifest = (ind.manifest as unknown[]).filter((e) => !isScript(e));
            changed = true;
        }
        if (first) {
            o.ext = { ...o.ext, [MIGRATED]: 1 };
            changed = true;
        }
    };
    migrate(doc);
    for (const p of (doc as { presets?: Array<{ state?: unknown }> }).presets ?? []) migrate(p?.state);
    if (changed) await storage.set(key, JSON.stringify(doc));
}
