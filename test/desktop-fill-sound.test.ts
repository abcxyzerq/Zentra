// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach } from 'vitest';
import { fillKind, registerFillSound } from '../desktop/trading/fill-sound';
import { audibleRange, playSound } from '../desktop/trading/sounds';
import { createTradeRouter } from '../desktop/trading/trade-route';
import type { TradeFeed } from '../desktop/trading/trade-feed';
import type { Mt5Position, Mt5Snapshot } from '../src/data/providers/mt5';

vi.mock('../desktop/trading/sounds', async (load) => ({ ...(await load<typeof import('../desktop/trading/sounds')>()), playSound: vi.fn(), preloadSound: vi.fn() }));

type Pos = Partial<Mt5Position> & { ticket: number };

/** A buy at 100 with its stop at 90 and target at 120, priced at 105 unless told otherwise. */
const pos = (p: Pos): Mt5Position =>
    ({ volume: 0.1, side: 'buy', price: 100, current: 105, sl: 90, tp: 120, profit: 5, ...p }) as Mt5Position;

const snap = (positions: Pos[], login = 1): Mt5Snapshot =>
    ({ account: { login, server: 'Demo' }, positions: positions.map(pos), orders: [] }) as unknown as Mt5Snapshot;

describe('which sound a fill plays', () => {
    it('an opened or grown position is an entry', () => {
        expect(fillKind(snap([{ ticket: 1 }]), snap([{ ticket: 1 }, { ticket: 2 }]))).toBe('entry');
        expect(fillKind(snap([{ ticket: 1 }]), snap([{ ticket: 1, volume: 0.2 }]))).toBe('entry');
    });

    it('a close near the take profit or the stop loss is that exit', () => {
        expect(fillKind(snap([{ ticket: 1, current: 119.8 }]), snap([]))).toBe('tp');
        expect(fillKind(snap([{ ticket: 1, current: 90.3, profit: -9.7 }]), snap([]))).toBe('sl');
        // A stop moved past the entry still reads as a stop loss, though it closed in profit.
        expect(fillKind(snap([{ ticket: 1, current: 102, sl: 102, profit: 2 }]), snap([]))).toBe('sl');
        // A partial close near the target.
        expect(fillKind(snap([{ ticket: 1, current: 119.9 }]), snap([{ ticket: 1, volume: 0.05 }]))).toBe('tp');
    });

    it('a close by hand far from both levels goes by its profit', () => {
        expect(fillKind(snap([{ ticket: 1, current: 101, tp: 120, sl: 0, profit: 1 }]), snap([]))).toBe('tp');
        expect(fillKind(snap([{ ticket: 1, current: 98, tp: 120, sl: 0, profit: -2 }]), snap([]))).toBe('sl');
        expect(fillKind(snap([{ ticket: 1, current: 98, tp: 0, sl: 0, profit: -2 }]), snap([]))).toBe('sl');
    });

    it('a stop loss outranks a take profit, and both outrank an entry', () => {
        expect(fillKind(snap([{ ticket: 1, current: 119.9 }, { ticket: 2, current: 90.1 }]), snap([{ ticket: 3 }]))).toBe('sl');
        expect(fillKind(snap([{ ticket: 1, current: 119.9 }]), snap([{ ticket: 3 }]))).toBe('tp');
    });

    it('stays quiet for unchanged positions, a missing snapshot, or another account', () => {
        expect(fillKind(snap([{ ticket: 1 }]), snap([{ ticket: 1, current: 110 }]))).toBeNull();
        expect(fillKind(null, snap([{ ticket: 1 }]))).toBeNull();
        expect(fillKind(snap([{ ticket: 1 }]), null)).toBeNull();
        expect(fillKind(snap([{ ticket: 1 }], 1), snap([{ ticket: 7 }], 2))).toBeNull();
    });
});

describe('sound trimming', () => {
    it('finds the first audible sample on any channel and the loudest one', () => {
        const left = new Float32Array([0, 0.001, 0, 0, 0.5, 0]);
        const right = new Float32Array([0, 0, 0, -0.2, 0, -0.9]);
        expect(audibleRange([left, right])).toEqual({ first: 3, peak: expect.closeTo(0.9, 5) });
        expect(audibleRange([new Float32Array(4)])).toEqual({ first: 0, peak: 0 });
    });
});

/** A feed whose snapshot the test sets, telling its listeners each time. */
function fakeFeed(first: Mt5Snapshot | null): TradeFeed & { emit(next: Mt5Snapshot): void } {
    const listeners = new Set<(s: Mt5Snapshot | null) => void>();
    let snapshot = first;
    return {
        get snapshot() {
            return snapshot;
        },
        emit(next: Mt5Snapshot) {
            snapshot = next;
            for (const cb of [...listeners]) cb(next);
        },
        on(cb: (s: Mt5Snapshot | null) => void) {
            listeners.add(cb);
            return () => listeners.delete(cb);
        },
    } as unknown as TradeFeed & { emit(next: Mt5Snapshot): void };
}

describe('execution sounds on every account', () => {
    beforeEach(() => {
        localStorage.clear();
        vi.mocked(playSound).mockClear();
    });

    it("sounds a replay's demo account fills, and a new session's empty start stays quiet", () => {
        const live = fakeFeed(snap([]));
        const router = createTradeRouter(live);
        registerFillSound(router);
        const host = document.createElement('div');
        host.className = 'vela-workspace';
        const demo = fakeFeed(snap([{ ticket: 1, current: 90.3, profit: -9.7 }], 0));
        router.setPaper(host, demo);
        expect(playSound).not.toHaveBeenCalled();
        demo.emit(snap([], 0)); // closed at its stop loss
        expect(playSound).toHaveBeenLastCalledWith('knockout', 60);
        demo.emit(snap([{ ticket: 2 }], 0));
        expect(playSound).toHaveBeenLastCalledWith('order-filled', 60);
        // The next session is a new feed: its account starts empty, which is no fill.
        router.setPaper(host, fakeFeed(snap([], 0)));
        live.emit(snap([{ ticket: 9 }]));
        expect(playSound).toHaveBeenCalledTimes(3);
    });
});
