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

async function runTool(tool: AgentTool, args: unknown, env: ToolEnv): Promise<ToolResult> {
    const bad = validateParams(tool.inputSchema, args);
    if (bad) return textResult(bad, true);
    const go = async (): Promise<ToolResult> => {
        try {
            const out = await tool.run(args as Record<string, unknown>, env);
            return isToolResult(out) ? out : textResult(JSON.stringify(out) ?? 'null');
        } catch (e) {
            return textResult(e instanceof Error ? e.message : String(e), true);
        }
    };
    if (!tool.mutates) return go();
    const next = mutating.then(go);
    mutating = next;
    return next;
}

/** Answers one MCP request. Throws for protocol errors (unknown method or tool). */
export async function handleRequest(tools: readonly AgentTool[], env: ToolEnv, method: string, params: unknown): Promise<unknown> {
    if (method === 'tools/list') {
        return { tools: tools.map(({ name, description, inputSchema }) => ({ name, description, inputSchema })) };
    }
    if (method === 'tools/call') {
        const p = isObject(params) ? params : {};
        const name = String(p.name);
        const tool = tools.find((t) => t.name === name);
        if (!tool) throw new Error(`unknown tool: ${name}`);
        env.recordCall(name);
        return runTool(tool, p.arguments ?? {}, env);
    }
    throw new Error(`unknown method: ${method}`);
}

interface AgentRequest {
    id: number;
    method: string;
    params: unknown;
}

/** Listens for the shell's `agent://request` events and replies through `agent_reply`. */
export function installAgentBridge(tools: readonly AgentTool[], env: ToolEnv): () => void {
    const t = tauri();
    if (!t?.event) return () => {};
    const { invoke } = t.core;
    const unlisten = t.event.listen<AgentRequest>('agent://request', ({ payload: { id, method, params } }) => {
        handleRequest(tools, env, method, params).then(
            (result) => void invoke('agent_reply', { id, result }).catch(() => {}),
            (e) => void invoke('agent_reply', { id, error: e instanceof Error ? e.message : String(e) }).catch(() => {}),
        );
    });
    return () => void unlisten.then((fn) => fn());
}
