// The live clock with its time zone: one button whose dropdown picks the zone. The bottom bar
// carries it at its right end; a shell without a bottom bar places it in the top bar instead.
import { msg } from '../core/i18n/message';
import { textOf } from '../core/i18n/text';
import { englishTranslator } from '../core/i18n/translator';
import type { Translator } from '../core/i18n/types';
import type { Unsubscribe } from '../core/util/types';
import { SecondClock, clockCorrection, type WallClock } from '../core/util/wall-clock';
import { DropdownMenu } from '@luxalgo/vela-ui/dropdown-menu';
import { injectChromeStyles } from '../ui/chromeStyles';
import { timezoneMenuRows, tzButtonLabel, resolveTimezone } from './timezones';
import { css } from '@luxalgo/vela-ui/css';
import { t } from '@luxalgo/vela-ui/t';

const STYLE_ID = 'vela-widget-tzclock';
const CSS = css`@layer vela.chrome {

.vela-bb-clock { font-variant-numeric: tabular-nums; color: ${t.fg.bright}; font-weight: 600; }
.vela-bb-tz {
    all: unset;
    box-sizing: border-box;
    height: 26px;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px;
    border-radius: ${t.radius.sm};
    font-weight: 600;
    color: ${t.fg.bright};
    white-space: nowrap;
    cursor: pointer;
}
.vela-bb-tz:hover { background: ${t.hover}; }

}`;

const TEXT = {
    timeZone: msg('widget.bottombar.timeZone', 'Time zone'),
};

export interface TimezoneClockOptions {
    /** The stored display-timezone choice — an IANA zone or the exchange rule. */
    timezone: string;
    /** The active chart's market zone, resolving the exchange rule. */
    exchangeTimezone?: string;
    /** The second pulse to tick on; omitted, the clock runs its own. */
    clock?: WallClock;
    onTimezone: (zone: string) => void;
    /** Where the zone menu opens: above the button in a bottom bar, below it in a top bar. */
    side: 'top' | 'bottom';
    /** Where the menu mounts (inside the themed shell). */
    host: HTMLElement;
    i18n?: Translator;
}

export class TimezoneClock {
    /** The button: the clock and the zone label. */
    readonly el: HTMLButtonElement;
    private readonly clockEl: HTMLElement;
    private readonly labelEl: HTMLElement;
    private readonly menu: DropdownMenu;
    private readonly unsubClock: Unsubscribe;
    private readonly i18n: Translator | null;
    private timezone: string;
    private exchangeTimezone: string | undefined;

    constructor(opts: TimezoneClockOptions) {
        this.i18n = opts.i18n ?? null;
        this.timezone = opts.timezone;
        this.exchangeTimezone = opts.exchangeTimezone;
        const doc = opts.host.ownerDocument;
        injectChromeStyles(STYLE_ID, CSS, doc);
        this.el = doc.createElement('button');
        this.el.className = 'vela-bb-tz';
        this.el.setAttribute('aria-label', textOf(this.i18n, TEXT.timeZone));
        this.clockEl = doc.createElement('span');
        this.clockEl.className = 'vela-bb-clock';
        this.labelEl = doc.createElement('span');
        this.labelEl.textContent = tzButtonLabel(this.displayZone);
        this.el.append(this.clockEl, this.labelEl);
        this.menu = new DropdownMenu({
            trigger: this.el,
            triggerId: `vela-tzclock-${opts.side}`,
            host: opts.host,
            side: opts.side,
            align: 'end',
            items: this.items(),
            onSelect: (zone) => {
                this.setTimezone(zone, this.exchangeTimezone);
                opts.onTimezone(zone);
            },
        });
        this.tick();
        this.unsubClock = (opts.clock ?? new SecondClock()).onTick(() => this.tick());
    }

    /** Reflect the stored choice and the active chart's market zone; unchanged inputs do nothing. */
    setTimezone(zone: string, exchangeTimezone?: string): void {
        if (zone === this.timezone && exchangeTimezone === this.exchangeTimezone) return;
        const choiceChanged = zone !== this.timezone;
        this.timezone = zone;
        this.exchangeTimezone = exchangeTimezone;
        this.labelEl.textContent = tzButtonLabel(this.displayZone);
        if (choiceChanged) this.menu.setItems(this.items());
        this.tick();
    }

    /** Re-read the label, the zone menu and the clock in the current language. */
    relocalize(): void {
        this.el.setAttribute('aria-label', textOf(this.i18n, TEXT.timeZone));
        this.menu.setItems(this.items());
        this.tick();
    }

    destroy(): void {
        this.unsubClock();
        this.menu.destroy();
        this.el.remove();
    }

    private get displayZone(): string {
        return resolveTimezone(this.timezone, this.exchangeTimezone);
    }

    private items() {
        return timezoneMenuRows(this.timezone, this.i18n).map((r) => ({ id: r.value, label: r.label, checked: r.checked }));
    }

    private tick(): void {
        this.clockEl.textContent = (this.i18n ?? englishTranslator()).format.clock(clockCorrection.now(), { timeZone: this.displayZone, surface: 'clock' });
    }
}
