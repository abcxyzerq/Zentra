import { type SerializedDrawing } from '../Drawing';
import type { SettingsSchema } from '../schema';
import { TEXT_FIELDS } from '../schema';
import { defaultText } from '../style';
import { PinnedLabel } from './PinnedLabel';

const TEXT_LABEL_SIZE_OPTIONS = [8, 10, 11, 12, 14, 16, 18, 20, 22, 24, 28, 32, 40].map((size) => ({
    value: String(size),
    label: String(size),
}));

/** A free-floating text annotation anchored to one point (top-left of the text). */
export class TextLabel extends PinnedLabel {
    readonly type = 'text' as const;

    constructor(init: Partial<SerializedDrawing> & { paneId: string }) {
        super(init);
        // Starts empty on purpose: placing one opens an inline editor whose placeholder invites the
        // text, so a seeded literal would only have to be selected and deleted.
        if (!this.text) this.text = { ...defaultText(), size: '22' };
    }

    schema(): SettingsSchema {
        return {
            fields: TEXT_FIELDS.map((field) => field.path === 'text.size' ? { ...field, options: TEXT_LABEL_SIZE_OPTIONS } : field),
            textIsContent: true,
        };
    }
}
