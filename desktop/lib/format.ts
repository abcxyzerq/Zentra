// Prices and money as the desktop shows them: fixed decimals with en-US grouping. Building a
// number formatter costs far more than using one, and price tags refresh on every chart frame,
// so each decimal count keeps its formatter.
const formatters = new Map<number, Intl.NumberFormat>();

export function formatPrice(value: number, digits: number): string {
    let f = formatters.get(digits);
    if (!f) formatters.set(digits, (f = new Intl.NumberFormat('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits })));
    return f.format(value);
}

export const money = (value: number): string => formatPrice(value, 2);
