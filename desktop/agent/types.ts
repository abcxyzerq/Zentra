import type { VelaWorkspace } from '../../src/workspace';
import type { SpecLookup } from '../indicators/script/engine';
import type { ScriptStore } from '../shell/script-store';
import type { AgentLog } from './log';

type JsonType = 'string' | 'number' | 'integer' | 'boolean' | 'object' | 'array' | 'null';

export interface JsonSchema {
    type: 'object';
    properties: Record<string, { type: JsonType | readonly string[]; description?: string; enum?: readonly unknown[] }>;
    required?: readonly string[];
}

export type ToolContent = { type: 'text'; text: string } | { type: 'image'; data: string; mimeType: string };

export interface ToolResult {
    content: ToolContent[];
    isError?: boolean;
}

export interface TabEntry {
    id: string;
    workspace: VelaWorkspace;
}

/** What a tool may touch. The app fills it in; tests pass fakes. */
export interface ToolEnv {
    tabs(): TabEntry[];
    front(): TabEntry | undefined;
    selectTab(id: string): boolean;
    scripts: ScriptStore;
    log: AgentLog;
    specOf?: SpecLookup;
    cpuMs(): Promise<number | null>;
    recordCall(name: string): void;
    /** The MT5 connection's status, for `get_state`; absent means unknown. */
    mt5Status?: () => unknown;
}

export interface AgentTool {
    name: string;
    description: string;
    inputSchema: JsonSchema;
    /** Mutating tools run one at a time, in call order. */
    mutates?: boolean;
    /** `session` tells one connected agent from another; absent when the client sent none. */
    run(params: Record<string, unknown>, env: ToolEnv, session?: string): Promise<unknown>;
}
