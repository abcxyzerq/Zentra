// Named sets of a strategy's inputs, saved from the Backtest panel (a sweep row or the current
// inputs), with the score of the run they came from.
import type { InputValue } from '../../src/plugin';
import { readJson, writeJson } from '../lib/storage';
import type { Values } from './strategy-values';

const KEY = 'zentra.backtest.presets';

/** The run a preset was saved from, so the list can show how it did. Percent of the starting capital. */
export interface PresetScore {
    symbol: string;
    timeframe: string;
    netPct: number;
    /** In-sample and out-of-sample net, when the run had an out-of-sample check. */
    isPct?: number;
    oosPct?: number;
    /** Whether it passed the overfit rules, when it was checked. */
    holds?: boolean;
    profitFactor: number | null;
    drawdownPct: number;
    trades: number;
}

export interface StrategyPreset {
    id: string;
    name: string;
    inputs: Values;
    /** Properties saved with it; without them, applying the preset keeps the current ones. */
    props?: Values;
    score?: PresetScore;
    savedAt: number;
}

type Store = Record<string, StrategyPreset[]>;

const isValue = (v: unknown): v is InputValue => typeof v === 'string' || typeof v === 'boolean' || (typeof v === 'number' && Number.isFinite(v));

function valuesOf(raw: unknown): Values | null {
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return null;
    const out: Values = {};
    for (const [k, v] of Object.entries(raw)) if (isValue(v)) out[k] = v;
    return out;
}

function presetOf(raw: unknown): StrategyPreset | null {
    if (!raw || typeof raw !== 'object') return null;
    const p = raw as Partial<StrategyPreset>;
    const inputs = valuesOf(p.inputs);
    if (typeof p.id !== 'string' || typeof p.name !== 'string' || !p.name.trim() || !inputs) return null;
    const props = p.props === undefined ? null : valuesOf(p.props);
    const s = p.score;
    const score = s && typeof s === 'object' && typeof s.symbol === 'string' && typeof s.timeframe === 'string' && Number.isFinite(s.netPct) ? s : undefined;
    return { id: p.id, name: p.name, inputs, ...(props ? { props } : {}), ...(score ? { score } : {}), savedAt: Number.isFinite(p.savedAt) ? p.savedAt! : 0 };
}

function load(): Store {
    const raw = readJson(KEY);
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {};
    const out: Store = {};
    for (const [id, list] of Object.entries(raw)) {
        if (!Array.isArray(list)) continue;
        const presets = list.map(presetOf).filter((p): p is StrategyPreset => p !== null);
        if (presets.length) out[id] = presets;
    }
    return out;
}

/** A strategy's presets, newest first. */
export const listPresets = (strategyId: string): StrategyPreset[] => [...(load()[strategyId] ?? [])].sort((a, b) => b.savedAt - a.savedAt);

/** Save a preset for a strategy. A preset of the same name is replaced. */
export function savePreset(strategyId: string, preset: Omit<StrategyPreset, 'id' | 'savedAt'>, now = Date.now()): StrategyPreset {
    const store = load();
    const name = preset.name.trim();
    const kept = (store[strategyId] ?? []).filter((p) => p.name !== name);
    const saved: StrategyPreset = { ...preset, name, id: `${now.toString(36)}-${Math.random().toString(36).slice(2, 7)}`, savedAt: now };
    store[strategyId] = [...kept, saved];
    writeJson(KEY, store);
    return saved;
}

export function deletePreset(strategyId: string, id: string): void {
    const store = load();
    const list = (store[strategyId] ?? []).filter((p) => p.id !== id);
    if (list.length) store[strategyId] = list;
    else delete store[strategyId];
    writeJson(KEY, store);
}
