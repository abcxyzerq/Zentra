import { describe, it, expect } from 'vitest';
import { DrawingInteraction } from '../src/renderers/native/drawings/DrawingInteraction';
import { createDrawing, type Drawing, type DrawingIntent, type DrawingTypeKey, type Projector } from '../src/core/drawings';

/** Linear projector: x = time, y = 100 − price, single pane 'price'. */
function fakeProjector(): Projector {
    return {
        xOf: (t) => t,
        yOf: (price, paneId) => (paneId === 'price' ? 100 - price : null),
        pxToPoint: (x, y) => ({ time: x, price: 100 - y }),
        paneIdAtY: () => 'price',
        width: 200,
        height: 100,
    };
}

/** The tools whose placement or handles were reworked to match the reference behavior. */
const TOOLS: DrawingTypeKey[] = [
    'trendline', 'box', 'fibretracement', 'position', 'shortposition', 'path', 'pricelabel', 'anchoredvolumeprofile',
    'fixedrangevp', 'hline', 'vline', 'text', 'gannbox',
];

/** Place `tool` with the strong magnet (a fake snap that rounds both axes to 10), then hand back its live drawing. */
function place(tool: DrawingTypeKey) {
    const intents: DrawingIntent[] = [];
    const drawings: Drawing[] = [];
    const selected = new Set<string>();
    const interaction = new DrawingInteraction({
        projector: fakeProjector,
        activeTool: () => (drawings.length === 0 ? tool : null),
        drawings: () => drawings,
        hoveredId: () => drawings[0]?.id ?? null,
        selectedIds: () => selected,
        emit: (i) => intents.push(i),
        changed: () => {},
        openSettings: () => {},
        snap: (pt) => ({ time: Math.round(pt.time / 10) * 10, price: Math.round(pt.price / 10) * 10 }),
        toolDefaults: () => undefined,
    });
    const anchors = createDrawing(tool, { paneId: 'price' })!.anchorSchema();
    interaction.move(13, 87, 'strong');
    interaction.down(13, 87, 'strong');
    interaction.up(13, 87);
    for (let k = 0; anchors.max > 1 && k < 6 && interaction.isPlacing(); k += 1) {
        const [x, y] = [44 + 10 * k, 56 - 10 * k];
        interaction.move(x, y, 'strong');
        interaction.down(x, y, 'strong');
        interaction.up(x, y);
    }
    if (interaction.isPlacing()) interaction.finishPlacing(false);
    const create = intents.find((i) => i.kind === 'create');
    if (create?.kind !== 'create') throw new Error(`${tool} was never created`);
    const drawing = createDrawing(tool, create.doc)!;
    drawings.push(drawing);
    selected.add(drawing.id);
    return { interaction, drawing, first: create.doc.anchors[0]! };
}

describe('magnet', () => {
    for (const tool of TOOLS) {
        it(`${tool}: the first anchor snaps on placement and every handle drag lands on the snapped grid`, () => {
            const { interaction, drawing, first } = place(tool);
            expect(first).toEqual({ time: 10, price: 10 });

            const proj = fakeProjector();
            const count = drawing.handlePoints(proj).length;
            expect(count).toBeGreaterThan(0);
            for (let i = 0; i < count; i += 1) {
                const [hx, hy] = drawing.handlePoints(proj)[i]!; // re-read: earlier drags moved the handles
                const before = drawing.anchors.map((a) => ({ ...a }));
                interaction.down(hx, hy, 'strong');
                interaction.move(hx + 17.3, hy + 11.7, 'strong');
                interaction.up(hx + 17.3, hy + 11.7);
                const entryMove = i === 0 && (tool === 'position' || tool === 'shortposition'); // the stop/target ride along by offset
                drawing.anchors.forEach((a, k) => {
                    if (entryMove && k > 0) return;
                    // A coordinate the drag changed must sit on the grid; a body drag would leave 17.3 offsets.
                    if (a.time !== before[k]!.time) expect(a.time % 10, `${tool} handle ${i} time`).toBe(0);
                    if (a.price !== before[k]!.price) expect(Math.abs(a.price % 10), `${tool} handle ${i} price`).toBe(0);
                });
            }
        });
    }
});
