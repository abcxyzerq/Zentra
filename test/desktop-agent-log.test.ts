// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import { createAgentLog } from '../desktop/agent/log';

describe('agent log', () => {
    it('captures console errors, window errors and unhandled rejections', () => {
        const log = createAgentLog();
        const stop = log.start();
        console.error('a');
        window.dispatchEvent(new ErrorEvent('error', { message: 'b' }));
        const ev = new Event('unhandledrejection') as Event & { reason?: unknown };
        ev.reason = new Error('c');
        window.dispatchEvent(ev);
        stop();
        expect(log.entries().map((e) => e.message)).toEqual(['a', 'b', 'Error: c']);
    });
    it('keeps the last 200 and filters by level and time', () => {
        const log = createAgentLog();
        const stop = log.start();
        for (let i = 0; i < 205; i++) console.warn(`w${i}`);
        console.error('e');
        stop();
        const all = log.entries();
        expect(all).toHaveLength(200);
        expect(all[0]?.message).toBe('w6');
        expect(log.entries({ level: 'error' }).map((e) => e.message)).toEqual(['e']);
        expect(log.entries({ since: Date.now() + 1000 })).toEqual([]);
    });
    it('restores the console on stop', () => {
        const err = console.error;
        const warn = console.warn;
        const stop = createAgentLog().start();
        expect(console.error).not.toBe(err);
        stop();
        expect(console.error).toBe(err);
        expect(console.warn).toBe(warn);
    });
});
