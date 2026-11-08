import { msg } from '../../i18n/message';
import type { SettingsSchema } from '../schema';
import { LINE_FIELDS, TEXT_FIELDS } from '../schema';
import { PathDrawing } from './PathDrawing';

/** A connected multi-point polyline that ends in an arrowhead (the painter adds the head). */
export class Path extends PathDrawing {
    readonly type = 'path' as const;

    constructor(init: ConstructorParameters<typeof PathDrawing>[0]) {
        super(init);
        this.style.arrowLeft ??= false;
        this.style.arrowRight ??= true;
    }

    override schema(): SettingsSchema {
        return {
            fields: [
                ...LINE_FIELDS,
                { path: 'style.arrowLeft', label: msg('drawing.arrow.arrowLeft', 'Head (start)'), kind: 'boolean', group: 'line' },
                { path: 'style.arrowRight', label: msg('drawing.arrow.arrowRight', 'Head (end)'), kind: 'boolean', group: 'line' },
                ...TEXT_FIELDS,
            ],
        };
    }
}
