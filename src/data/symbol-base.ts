// The BASE-asset heuristic behind the shells' initials badges — DOM-free on purpose,
// so a provider can import it without touching the widget layer.
import type { SymbolDescriptor } from '../core/ports/DataProvider';

/** The BASE asset of a descriptor — the description's first segment ("BTC / USDT"),
 *  else the ticker with common quote suffixes stripped. */
export function baseOf(d: Pick<SymbolDescriptor, 'ticker' | 'description'>): string {
    const fromDesc = d.description?.split('/')[0]?.trim();
    if (fromDesc) return fromDesc.replace(/\s+Perpetual$/i, '');
    return d.ticker.replace(/[-_/]?(USDT|USDC|USD1|USDS|BUSD|USD|EUR|PERP)$/i, '') || d.ticker;
}
