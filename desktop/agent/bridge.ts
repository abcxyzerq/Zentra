import { tauri } from '../lib/tauri';
import type { AgentTool, JsonSchema, ToolEnv, ToolResult } from './types';

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);

const typeOk = (type: string, v: unknown): boolean => {
    switch (type) {
        case 'integer':
            return Number.isInteger(v);
        case 'number':
            return typeof v === 'number' && Number.isFinite(v);
        case 'array':
            return Array.isArray(v);
        case 'object':
            return isObject(v);
        case 'null':
            return v === null;
        default:
            return typeof v === type;
    }
};

/** Returns the first problem with `params`, or null. Unknown keys are ignored. */
export function validateParams(schema: JsonSchema, params: unknown): string | null {
    if (!isObject(params)) return 'arguments must be an object';
    for (const key of schema.required ?? []) if (params[key] === undefined) return `missing required parameter: ${key}`;
    for (const [key, spec] of Object.entries(schema.properties)) {
        const v = params[key];
        if (v === undefined) continue;
        const types = typeof spec.type === 'string' ? [spec.type] : spec.type;
        if (!types.some((t) => typeOk(t, v))) return `parameter ${key} must be ${types.join(' or ')}`;
        if (spec.enum && !spec.enum.includes(v)) return `parameter ${key} must be one of ${spec.enum.join(', ')}`;
    }
    return null;
}

const textResult = (text: string, isError?: boolean): ToolResult => ({
    content: [{ type: 'text', text }],
    ...(isError ? { isError } : {}),
});

const isToolResult = (v: unknown): v is ToolResult => isObject(v) && Array.isArray(v.content);

// One queue for every mutating tool, so agent edits apply in call order.
let mutating: Promise<unknown> = Promise.resolve();

const MAX_MS = 600_000;

/** Same budget as the Rust side, so a hung tool cannot hold the queue past the caller's own timeout. */
function budgetMs(name: string, args: Record<string, unknown>): number {
    if (name === 'backtest' || name === 'backtest_sweep') return MAX_MS;
    const extra = name === 'perf_sample' && typeof args.durationMs === 'number' ? args.durationMs : 0;
    return Math.min(30_000 + Math.max(0, extra), MAX_MS);
}

/** When the request arrived (the budget counts from here) and whether the bridge that took it still runs. */
interface RequestOrigin {
    arrivedAt?: number;
    alive?: () => boolean;
    /** The caller's MCP session id. */
    session?: string;
}

async function runTool(tool: AgentTool, args: unknown, env: ToolEnv, origin: RequestOrigin): Promise<ToolResult> {
    const bad = validateParams(tool.inputSchema, args);
    if (bad) return textResult(bad, true);
    const arrivedAt = origin.arrivedAt ?? Date.now();
    const go = async (): Promise<ToolResult> => {
        // A queued call waits its turn: refuse it when the caller has given up or the bridge is off.
        if (origin.alive && !origin.alive()) return textResult('agent bridge turned off', true);
        const left = budgetMs(tool.name, args as Record<string, unknown>) - (Date.now() - arrivedAt);
        if (left <= 0) return textResult('Zentra did not answer in time', true);
        let timer: ReturnType<typeof setTimeout> | undefined;
        const timeout = new Promise<never>((_, reject) => {
            timer = setTimeout(() => reject(new Error('Zentra did not answer in time')), left);
        });
        try {
            const out = await Promise.race([tool.run(args as Record<string, unknown>, env, origin.session), timeout]);
            return isToolResult(out) ? out : textResult(JSON.stringify(out) ?? 'null');
        } catch (e) {
            return textResult(e instanceof Error ? e.message : String(e), true);
        } finally {
            clearTimeout(timer);
        }
    };
    if (!tool.mutates) return go();
    const next = mutating.then(go);
    mutating = next;
    return next;
}

/** Answers one MCP request. Throws for protocol errors (unknown method or tool). */
export async function handleRequest(tools: readonly AgentTool[], env: ToolEnv, method: string, params: unknown, origin: RequestOrigin = {}): Promise<unknown> {
    if (method === 'tools/list') {
        return { tools: tools.map(({ name, description, inputSchema }) => ({ name, description, inputSchema })) };
    }
    if (method === 'tools/call') {
        const p = isObject(params) ? params : {};
        const name = String(p.name);
        const tool = tools.find((t) => t.name === name);
        if (!tool) throw new Error(`unknown tool: ${name}`);
        env.recordCall(name);
        return runTool(tool, p.arguments ?? {}, env, origin);
    }
    throw new Error(`unknown method: ${method}`);
}

interface AgentRequest {
    id: number;
    method: string;
    params: unknown;
    session?: string | null;
}

/** Listens for the shell's `agent://request` events and replies through `agent_reply`. */
export function installAgentBridge(tools: readonly AgentTool[], env: ToolEnv): () => void {
    const t = tauri();
    if (!t?.event) return () => {};
    const { invoke } = t.core;
    let alive = true;
    const unlisten = t.event.listen<AgentRequest>('agent://request', ({ payload: { id, method, params, session } }) => {
        handleRequest(tools, env, method, params, { arrivedAt: Date.now(), alive: () => alive, ...(session ? { session } : {}) }).then(
            (result) => void invoke('agent_reply', { id, result }).catch(() => {}),
            (e) => void invoke('agent_reply', { id, error: e instanceof Error ? e.message : String(e) }).catch(() => {}),
        );
    });
    return () => {
        alive = false;
        void unlisten.then((fn) => fn());
    };
}
