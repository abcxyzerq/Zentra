import type { SymbolDescriptor } from '../../../core/ports/DataProvider';

// Most icons are self-contained inline SVG data URIs (offline-first, instant, and CORS-safe for
// PNG export). Long-tail crypto coins not in the built-in vector set fall back to Ledger's CDN
// (which serves `Access-Control-Allow-Origin: *`), and missing icons degrade to the initials badge.
const coinCdn = (base: string): string => `https://crypto-icons.ledger.com/${encodeURIComponent(base)}.png`;

const svgUri = (body: string): string =>
    `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">${body}</svg>`)}`;

const cache = new Map<string, string>();
const cached = (key: string, build: () => string): string => {
    let hit = cache.get(key);
    if (!hit) {
        hit = build();
        cache.set(key, hit);
    }
    return hit;
};

/** Single circular vector badge clipped cleanly inside a 32x32 frame. */
const singleCircle = (key: string, art: string): string =>
    cached(`1:${key}`, () => svgUri(`<defs><clipPath id="c"><circle cx="16" cy="16" r="15.5"/></clipPath></defs><g clip-path="url(#c)">${art}</g>`));

/**
 * Dual overlapping circular badge with a transparent crescent mask between the front (base,
 * bottom-left) and back (quote, top-right) circles so it blends cleanly over any surface.
 */
const dualCircle = (frontKey: string, frontArt: string, backKey: string, backArt: string): string =>
    cached(`2:${frontKey}:${backKey}`, () =>
        svgUri(
            `<defs>` +
                `<clipPath id="cb"><circle cx="21" cy="11" r="10.5"/></clipPath>` +
                `<clipPath id="cf"><circle cx="11" cy="21" r="10.5"/></clipPath>` +
                `<mask id="m"><rect width="32" height="32" fill="#fff"/><circle cx="11" cy="21" r="12.3" fill="#000"/></mask>` +
                `</defs>` +
                `<g mask="url(#m)" clip-path="url(#cb)"><g transform="translate(10.5 0.5) scale(0.65625)">${backArt}</g></g>` +
                `<g clip-path="url(#cf)"><g transform="translate(0.5 10.5) scale(0.65625)">${frontArt}</g></g>`,
        ),
    );

/** Flat geometric country/union flags drawn in a 32x32 coordinate space. */
const FLAGS: Readonly<Record<string, string>> = {
    us:
        `<rect width="32" height="32" fill="#fff"/>` +
        `<g fill="#d32f2f"><rect y="0" width="32" height="2.6"/><rect y="5.2" width="32" height="2.6"/><rect y="10.4" width="32" height="2.6"/><rect y="15.6" width="32" height="2.6"/><rect y="20.8" width="32" height="2.6"/><rect y="26" width="32" height="2.6"/><rect y="30.2" width="32" height="1.8"/></g>` +
        `<rect width="16.5" height="16.5" fill="#1e3a8a"/>` +
        `<g fill="#fff"><circle cx="4" cy="4" r="1.1"/><circle cx="8.2" cy="4" r="1.1"/><circle cx="12.4" cy="4" r="1.1"/><circle cx="6.1" cy="7.5" r="1.1"/><circle cx="10.3" cy="7.5" r="1.1"/><circle cx="14.2" cy="7.5" r="1.1"/><circle cx="4" cy="11" r="1.1"/><circle cx="8.2" cy="11" r="1.1"/><circle cx="12.4" cy="11" r="1.1"/><circle cx="6.1" cy="14" r="1.1"/><circle cx="10.3" cy="14" r="1.1"/></g>`,
    eu:
        `<rect width="32" height="32" fill="#1d4ed8"/>` +
        `<g fill="#facc15"><circle cx="16" cy="6.2" r="1.35"/><circle cx="20.9" cy="7.5" r="1.35"/><circle cx="24.5" cy="11.1" r="1.35"/><circle cx="25.8" cy="16" r="1.35"/><circle cx="24.5" cy="20.9" r="1.35"/><circle cx="20.9" cy="24.5" r="1.35"/><circle cx="16" cy="25.8" r="1.35"/><circle cx="11.1" cy="24.5" r="1.35"/><circle cx="7.5" cy="20.9" r="1.35"/><circle cx="6.2" cy="16" r="1.35"/><circle cx="7.5" cy="11.1" r="1.35"/><circle cx="11.1" cy="7.5" r="1.35"/></g>`,
    gb:
        `<rect width="32" height="32" fill="#1e3a8a"/>` +
        `<path d="M0 0L32 32M32 0L0 32" stroke="#fff" stroke-width="6.5"/>` +
        `<path d="M0 0L32 32M32 0L0 32" stroke="#dc2626" stroke-width="3.2"/>` +
        `<path d="M16 0V32M0 16H32" stroke="#fff" stroke-width="9"/>` +
        `<path d="M16 0V32M0 16H32" stroke="#dc2626" stroke-width="5.2"/>`,
    jp: `<rect width="32" height="32" fill="#f8fafc"/><circle cx="16" cy="16" r="7.5" fill="#dc2626"/>`,
    ch: `<rect width="32" height="32" fill="#dc2626"/><rect x="13" y="7" width="6" height="18" rx="1" fill="#fff"/><rect x="7" y="13" width="18" height="6" rx="1" fill="#fff"/>`,
    ca:
        `<rect width="32" height="32" fill="#fff"/><rect width="8.5" height="32" fill="#dc2626"/><rect x="23.5" width="8.5" height="32" fill="#dc2626"/>` +
        `<path d="M16 8.5l1.6 3.8 2.4-.9-.9 3.3 2.7 1.1-1.6 1.5.5 1.8-3.8-.5v3.9h-1.8v-3.9l-3.8.5.5-1.8-1.6-1.5 2.7-1.1-.9-3.3 2.4.9z" fill="#dc2626"/>`,
    au:
        `<rect width="32" height="32" fill="#1e3a8a"/>` +
        `<path d="M0 0L16 16M16 0L0 16" stroke="#fff" stroke-width="3"/><path d="M0 0L16 16M16 0L0 16" stroke="#dc2626" stroke-width="1.5"/>` +
        `<path d="M8 0V16M0 8H16" stroke="#fff" stroke-width="4.5"/><path d="M8 0V16M0 8H16" stroke="#dc2626" stroke-width="2.5"/>` +
        `<g fill="#fff"><circle cx="9.5" cy="23" r="2.2"/><circle cx="24" cy="10" r="1.3"/><circle cx="26.5" cy="16.5" r="1.4"/><circle cx="22.5" cy="21" r="1.3"/><circle cx="24.5" cy="25.5" r="1.5"/></g>`,
    nz:
        `<rect width="32" height="32" fill="#1e3a8a"/>` +
        `<path d="M0 0L16 16M16 0L0 16" stroke="#fff" stroke-width="3"/><path d="M0 0L16 16M16 0L0 16" stroke="#dc2626" stroke-width="1.5"/>` +
        `<path d="M8 0V16M0 8H16" stroke="#fff" stroke-width="4.5"/><path d="M8 0V16M0 8H16" stroke="#dc2626" stroke-width="2.5"/>` +
        `<g fill="#ef4444" stroke="#fff" stroke-width="0.9"><circle cx="23.5" cy="9.5" r="1.7"/><circle cx="26.5" cy="16" r="1.5"/><circle cx="20.5" cy="16.5" r="1.5"/><circle cx="23.5" cy="24" r="1.9"/></g>`,
    de: `<rect width="32" height="10.7" fill="#18181b"/><rect y="10.7" width="32" height="10.7" fill="#dc2626"/><rect y="21.4" width="32" height="10.6" fill="#facc15"/>`,
    fr: `<rect width="10.7" height="32" fill="#1d4ed8"/><rect x="10.7" width="10.7" height="32" fill="#f8fafc"/><rect x="21.4" width="10.6" height="32" fill="#dc2626"/>`,
    es: `<rect width="32" height="8" fill="#dc2626"/><rect y="8" width="32" height="16" fill="#facc15"/><rect y="24" width="32" height="8" fill="#dc2626"/><rect x="7" y="12" width="4.5" height="8" rx="1.2" fill="#b91c1c"/>`,
    cn:
        `<rect width="32" height="32" fill="#dc2626"/>` +
        `<polygon points="9,6 10.1,9.3 13.5,9.3 10.7,11.3 11.8,14.6 9,12.6 6.2,14.6 7.3,11.3 4.5,9.3 7.9,9.3" fill="#facc15"/>` +
        `<circle cx="16.5" cy="6.5" r="1.1" fill="#facc15"/><circle cx="18.5" cy="9.5" r="1.1" fill="#facc15"/><circle cx="18.5" cy="13" r="1.1" fill="#facc15"/><circle cx="16.5" cy="16" r="1.1" fill="#facc15"/>`,
    hk:
        `<rect width="32" height="32" fill="#dc2626"/>` +
        `<g fill="#fff" transform="translate(16 16)"><ellipse rx="2.4" ry="5.5" transform="rotate(0) translate(0 -5.5)"/><ellipse rx="2.4" ry="5.5" transform="rotate(72) translate(0 -5.5)"/><ellipse rx="2.4" ry="5.5" transform="rotate(144) translate(0 -5.5)"/><ellipse rx="2.4" ry="5.5" transform="rotate(216) translate(0 -5.5)"/><ellipse rx="2.4" ry="5.5" transform="rotate(288) translate(0 -5.5)"/></g>`,
    sg:
        `<rect width="32" height="16" fill="#dc2626"/><rect y="16" width="32" height="16" fill="#f8fafc"/>` +
        `<circle cx="10.5" cy="8.2" r="4.8" fill="#fff"/><circle cx="12.2" cy="8.2" r="4.1" fill="#dc2626"/>` +
        `<g fill="#fff"><circle cx="14.5" cy="6.2" r="0.9"/><circle cx="16.8" cy="7.6" r="0.9"/><circle cx="16" cy="10.2" r="0.9"/><circle cx="13.2" cy="10.2" r="0.9"/><circle cx="12.5" cy="7.6" r="0.9"/></g>`,
    dk: `<rect width="32" height="32" fill="#dc2626"/><rect x="10" width="4.5" height="32" fill="#fff"/><rect y="13.8" width="32" height="4.5" fill="#fff"/>`,
    no: `<rect width="32" height="32" fill="#dc2626"/><rect x="9" width="7" height="32" fill="#fff"/><rect y="12.5" width="32" height="7" fill="#fff"/><rect x="10.8" width="3.4" height="32" fill="#1e3a8a"/><rect y="14.3" width="32" height="3.4" fill="#1e3a8a"/>`,
    se: `<rect width="32" height="32" fill="#1d4ed8"/><rect x="10" width="4.8" height="32" fill="#facc15"/><rect y="13.6" width="32" height="4.8" fill="#facc15"/>`,
    pl: `<rect width="32" height="16" fill="#f8fafc"/><rect y="16" width="32" height="16" fill="#dc2626"/>`,
    cz: `<rect width="32" height="16" fill="#f8fafc"/><rect y="16" width="32" height="16" fill="#dc2626"/><polygon points="0,0 16,16 0,32" fill="#1d4ed8"/>`,
    hu: `<rect width="32" height="10.7" fill="#dc2626"/><rect y="10.7" width="32" height="10.7" fill="#f8fafc"/><rect y="21.4" width="32" height="10.6" fill="#15803d"/>`,
    tr:
        `<rect width="32" height="32" fill="#dc2626"/><circle cx="13.5" cy="16" r="6.8" fill="#fff"/><circle cx="15.3" cy="16" r="5.5" fill="#dc2626"/>` +
        `<polygon points="21,12.5 22,15 24.6,15 22.5,16.5 23.3,19 21,17.5 18.7,19 19.5,16.5 17.4,15 20,15" fill="#fff"/>`,
    za:
        `<rect width="32" height="11" fill="#dc2626"/><rect y="21" width="32" height="11" fill="#1d4ed8"/><rect y="11" width="32" height="10" fill="#fff"/>` +
        `<path d="M0 0L14 16L0 32" fill="#18181b"/><path d="M0 3L11.5 16L0 29" fill="none" stroke="#facc15" stroke-width="2.2"/><path d="M0 0L14 16H32M0 32L14 16" fill="none" stroke="#15803d" stroke-width="5.2"/>`,
    mx: `<rect width="10.7" height="32" fill="#15803d"/><rect x="10.7" width="10.7" height="32" fill="#f8fafc"/><rect x="21.4" width="10.6" height="32" fill="#dc2626"/><circle cx="16" cy="16" r="3" fill="#92400e"/>`,
    br: `<rect width="32" height="32" fill="#15803d"/><polygon points="16,5 28,16 16,27 4,16" fill="#facc15"/><circle cx="16" cy="16" r="5.4" fill="#1e3a8a"/><path d="M11 15.2a8 8 0 0 1 10 2.1" fill="none" stroke="#fff" stroke-width="1.4"/>`,
    in: `<rect width="32" height="10.7" fill="#f97316"/><rect y="10.7" width="32" height="10.7" fill="#f8fafc"/><rect y="21.4" width="32" height="10.6" fill="#15803d"/><circle cx="16" cy="16" r="3.4" fill="none" stroke="#1e3a8a" stroke-width="1.3"/>`,
    kr: `<rect width="32" height="32" fill="#f8fafc"/><circle cx="16" cy="16" r="6.8" fill="#dc2626"/><path d="M9.2 16a6.8 6.8 0 0 0 13.6 0a3.4 3.4 0 0 1-6.8 0a3.4 3.4 0 0 0-6.8 0z" fill="#1d4ed8"/>`,
    il: `<rect width="32" height="32" fill="#f8fafc"/><rect y="4" width="32" height="3.2" fill="#1d4ed8"/><rect y="24.8" width="32" height="3.2" fill="#1d4ed8"/><polygon points="16,10.5 21,19 11,19" fill="none" stroke="#1d4ed8" stroke-width="1.5"/><polygon points="16,21.5 21,13 11,13" fill="none" stroke="#1d4ed8" stroke-width="1.5"/>`,
    ru: `<rect width="32" height="10.7" fill="#f8fafc"/><rect y="10.7" width="32" height="10.7" fill="#1d4ed8"/><rect y="21.4" width="32" height="10.6" fill="#dc2626"/>`,
    th: `<rect width="32" height="5.3" fill="#dc2626"/><rect y="5.3" width="32" height="5.3" fill="#f8fafc"/><rect y="10.6" width="32" height="10.8" fill="#1e3a8a"/><rect y="21.4" width="32" height="5.3" fill="#f8fafc"/><rect y="26.7" width="32" height="5.3" fill="#dc2626"/>`,
    tw: `<rect width="32" height="32" fill="#dc2626"/><rect width="16" height="16" fill="#1e3a8a"/><circle cx="8" cy="8" r="3.8" fill="#fff"/>`,
    cl: `<rect width="32" height="16" fill="#f8fafc"/><rect y="16" width="32" height="16" fill="#dc2626"/><rect width="14" height="16" fill="#1e3a8a"/><circle cx="7" cy="8" r="2.6" fill="#fff"/>`,
    co: `<rect width="32" height="16" fill="#facc15"/><rect y="16" width="32" height="8" fill="#1d4ed8"/><rect y="24" width="32" height="8" fill="#dc2626"/>`,
    id: `<rect width="32" height="16" fill="#dc2626"/><rect y="16" width="32" height="16" fill="#f8fafc"/>`,
    my: `<rect width="32" height="32" fill="#fff"/><g fill="#dc2626"><rect y="0" width="32" height="3.2"/><rect y="6.4" width="32" height="3.2"/><rect y="12.8" width="32" height="3.2"/><rect y="19.2" width="32" height="3.2"/><rect y="25.6" width="32" height="3.2"/></g><rect width="16" height="16" fill="#1e3a8a"/><circle cx="7.5" cy="8" r="3.8" fill="#facc15"/><circle cx="9" cy="8" r="3.1" fill="#1e3a8a"/>`,
    ph: `<rect width="32" height="16" fill="#1d4ed8"/><rect y="16" width="32" height="16" fill="#dc2626"/><polygon points="0,0 14,16 0,32" fill="#f8fafc"/><circle cx="5.5" cy="16" r="2.6" fill="#facc15"/>`,
    sa: `<rect width="32" height="32" fill="#15803d"/><rect x="7" y="13" width="18" height="2.4" rx="1.2" fill="#fff"/><rect x="9" y="18" width="14" height="1.8" rx=".9" fill="#fff"/>`,
    ae: `<rect width="9" height="32" fill="#dc2626"/><rect x="9" width="23" height="10.7" fill="#15803d"/><rect x="9" y="10.7" width="23" height="10.7" fill="#f8fafc"/><rect x="9" y="21.4" width="23" height="10.6" fill="#18181b"/>`,
};

/** ISO currency → the flag of the country (or union) that issues it. */
const CURRENCY_FLAG: Readonly<Record<string, string>> = {
    USD: 'us', EUR: 'eu', GBP: 'gb', JPY: 'jp', CHF: 'ch', CAD: 'ca', AUD: 'au', NZD: 'nz',
    DKK: 'dk', NOK: 'no', SEK: 'se', PLN: 'pl', CZK: 'cz', HUF: 'hu', TRY: 'tr', ZAR: 'za',
    MXN: 'mx', BRL: 'br', HKD: 'hk', SGD: 'sg', CNH: 'cn', CNY: 'cn', INR: 'in', KRW: 'kr',
    ILS: 'il', RUB: 'ru', THB: 'th', TWD: 'tw', CLP: 'cl', COP: 'co', IDR: 'id', MYR: 'my',
    PHP: 'ph', SAR: 'sa', AED: 'ae',
};

const indexBadge = (label: string, bg: string, fg = '#fff', size = 11.5): string =>
    `<rect width="32" height="32" fill="${bg}"/>` +
    `<text x="16" y="${16 + size * 0.36}" text-anchor="middle" font-family="system-ui,-apple-system,'Segoe UI',sans-serif" font-size="${size}" font-weight="800" letter-spacing="-0.03em" fill="${fg}">${label}</text>`;

const COMMODITY_ART = {
    gold:
        `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fde047"/><stop offset="1" stop-color="#ca8a04"/></linearGradient></defs>` +
        `<rect width="32" height="32" fill="url(#g)"/>` +
        `<path d="M8 21.5L10.8 11.5h10.4L24 21.5z" fill="#713f12" fill-opacity=".22" transform="translate(0 1.2)"/>` +
        `<path d="M8 21L10.8 11h10.4L24 21z" fill="#fef08a"/>` +
        `<path d="M10.8 11h10.4l-1.5 3.2h-7.4z" fill="#fffbeb"/>` +
        `<path d="M8 21l2.8-10 1.5 3.2L10.4 21z" fill="#eab308"/>`,
    silver:
        `<defs><linearGradient id="s" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#f1f5f9"/><stop offset="1" stop-color="#64748b"/></linearGradient></defs>` +
        `<rect width="32" height="32" fill="url(#s)"/>` +
        `<path d="M8 21L10.8 11h10.4L24 21z" fill="#e2e8f0"/>` +
        `<path d="M10.8 11h10.4l-1.5 3.2h-7.4z" fill="#ffffff"/>` +
        `<path d="M8 21l2.8-10 1.5 3.2L10.4 21z" fill="#94a3b8"/>`,
    platinum:
        `<defs><linearGradient id="p" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#e0e7ff"/><stop offset="1" stop-color="#6366f1"/></linearGradient></defs>` +
        `<rect width="32" height="32" fill="url(#p)"/>` +
        `<text x="16" y="20.5" text-anchor="middle" font-family="system-ui,-apple-system,sans-serif" font-size="13" font-weight="800" fill="#1e1b4b">Pt</text>`,
    palladium:
        `<defs><linearGradient id="d" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#ccfbf1"/><stop offset="1" stop-color="#0f766e"/></linearGradient></defs>` +
        `<rect width="32" height="32" fill="url(#d)"/>` +
        `<text x="16" y="20.5" text-anchor="middle" font-family="system-ui,-apple-system,sans-serif" font-size="13" font-weight="800" fill="#134e4a">Pd</text>`,
    copper:
        `<defs><linearGradient id="c" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#fdba74"/><stop offset="1" stop-color="#9a3412"/></linearGradient></defs>` +
        `<rect width="32" height="32" fill="url(#c)"/>` +
        `<text x="16" y="20.5" text-anchor="middle" font-family="system-ui,-apple-system,sans-serif" font-size="13" font-weight="800" fill="#fff7ed">Cu</text>`,
    oil:
        `<rect width="32" height="32" fill="#18181b"/>` +
        `<path d="M16 6.2c-4.2 5.7-7 9.6-7 13.1a7 7 0 0 0 14 0c0-3.5-2.8-7.4-7-13.1z" fill="#f59e0b"/>` +
        `<path d="M13.2 19.2c0 1.8 1.2 3.1 2.8 3.4-2.2.3-4.1-1.3-4.1-3.5 0-1.6.9-3.5 2.1-5.4-.5 1.8-.8 3.6-.8 5.5z" fill="#fef3c7" fill-opacity=".65"/>`,
    gas:
        `<rect width="32" height="32" fill="#0284c7"/>` +
        `<path d="M16.4 6c.9 4.2-2.2 6.2-3.9 8.6-1.5 2-2.5 3.8-2.5 6.1a6 6 0 0 0 12 0c0-2.1-.9-3.8-2-5.2-.4 1.6-1.3 2.6-2.5 3 .8-4.4-.2-8.7-1.1-12.5z" fill="#fff"/>`,
} as const;

/** Offline vector badges for the most traded crypto coins. */
const CRYPTO_ART: Readonly<Record<string, string>> = {
    BTC:
        `<rect width="32" height="32" fill="#f7931a"/>` +
        `<path d="M21.4 14.3c.3-2-1.2-3.1-3.3-3.8l.7-2.7-1.6-.4-.7 2.6-1.3-.3.7-2.6-1.6-.4-.7 2.7-3.3-.8-.4 1.7s1.2.3 1.2.3c.7.2.8.6.8 1l-1.9 7.5c-.1.3-.4.7-1 .5l-1.2-.3-.8 1.9 3.1.8-.7 2.8 1.6.4.7-2.7 1.3.3-.7 2.7 1.6.4.7-2.8c2.8.5 4.9.3 5.8-2.2.7-2 0-3.2-1.5-4 1.1-.2 1.9-1 2.1-2.5zm-3.8 5.3c-.5 2-3.9.9-5 .7l.9-3.6c1.1.3 4.6.8 4.1 2.9zm.5-5.3c-.5 1.8-3.3.9-4.2.7l.8-3.2c.9.2 3.9.7 3.4 2.5z" fill="#fff"/>`,
    ETH:
        `<rect width="32" height="32" fill="#627eea"/>` +
        `<polygon points="16,5.5 9.8,16.2 16,19.8 22.2,16.2" fill="#fff" fill-opacity=".9"/>` +
        `<polygon points="16,5.5 16,19.8 22.2,16.2" fill="#fff"/>` +
        `<polygon points="16,21.2 9.8,17.6 16,26.5 22.2,17.6" fill="#fff" fill-opacity=".85"/>` +
        `<polygon points="16,21.2 16,26.5 22.2,17.6" fill="#fff"/>`,
    SOL:
        `<defs><linearGradient id="sol" x1="0" y1="1" x2="1" y2="0"><stop offset="0" stop-color="#9945ff"/><stop offset="1" stop-color="#14f195"/></linearGradient></defs>` +
        `<rect width="32" height="32" fill="#111318"/>` +
        `<g fill="url(#sol)"><path d="M9.5 11.4l2.1-2.2h11.6c.4 0 .6.5.3.8l-2.1 2.2H9.8c-.4 0-.6-.5-.3-.8z"/><path d="M9.5 21.8l2.1-2.2h11.6c.4 0 .6.5.3.8l-2.1 2.2H9.8c-.4 0-.6-.5-.3-.8z"/><path d="M22.5 16.6l-2.1-2.2H8.8c-.4 0-.6.5-.3.8l2.1 2.2h11.6c.4 0 .6-.5.3-.8z"/></g>`,
    XRP: `<rect width="32" height="32" fill="#181c22"/><path d="M9 9.5h2.9l4.1 4.1 4.1-4.1H23l-5.6 5.5a2 2 0 0 1-2.8 0L9 9.5zm14 13h-2.9L16 18.4l-4.1 4.1H9l5.6-5.5a2 2 0 0 1 2.8 0L23 22.5z" fill="#fff"/>`,
    BNB: `<rect width="32" height="32" fill="#f3ba2f"/><path d="M16 7.5l3.8 3.8-1.9 1.9L16 11.3l-1.9 1.9-1.9-1.9L16 7.5zm0 17l-3.8-3.8 1.9-1.9 1.9 1.9 1.9-1.9 1.9 1.9L16 24.5zM7.5 16l2.3-2.3 2.3 2.3-2.3 2.3L7.5 16zm17 0l-2.3 2.3-2.3-2.3 2.3-2.3 2.3 2.3zM16 13.7l2.3 2.3-2.3 2.3-2.3-2.3 2.3-2.3z" fill="#fff"/>`,
    DOGE: `<rect width="32" height="32" fill="#c2a633"/><text x="16.5" y="21.5" text-anchor="middle" font-family="system-ui,-apple-system,sans-serif" font-size="16" font-weight="800" fill="#fff">D</text><rect x="9.5" y="15" width="9" height="2.2" rx="1" fill="#fff"/>`,
    ADA:
        `<rect width="32" height="32" fill="#0033ad"/>` +
        `<g fill="#fff"><circle cx="16" cy="16" r="2.1"/><circle cx="16" cy="10.2" r="1.4"/><circle cx="21" cy="13.1" r="1.4"/><circle cx="21" cy="18.9" r="1.4"/><circle cx="16" cy="21.8" r="1.4"/><circle cx="11" cy="18.9" r="1.4"/><circle cx="11" cy="13.1" r="1.4"/><circle cx="16" cy="6.6" r=".9"/><circle cx="24.2" cy="11.3" r=".9"/><circle cx="24.2" cy="20.7" r=".9"/><circle cx="16" cy="25.4" r=".9"/><circle cx="7.8" cy="20.7" r=".9"/><circle cx="7.8" cy="11.3" r=".9"/></g>`,
    LTC: `<rect width="32" height="32" fill="#345d9d"/><path d="M13.5 9.5h3.6l-1.9 7.2 2.4-.9-.5 2-2.4.9-.8 2.8h7.5l-.7 2.8H9.5l1.6-6.1-2 .7.5-2 2-.7 1.9-6.7z" fill="#fff"/>`,
    LINK: `<rect width="32" height="32" fill="#2a5ada"/><polygon points="16,7.5 23.4,11.8 23.4,20.2 16,24.5 8.6,20.2 8.6,11.8" fill="none" stroke="#fff" stroke-width="3.2" stroke-linejoin="round"/>`,
    AVAX:
        `<rect width="32" height="32" fill="#e84142"/>` +
        `<path d="M16.2 8.5l5.8 10.2c.5.9-.1 2-1.2 2h-9.6c-1 0-1.7-1.1-1.2-2l5.8-10.2c.5-.9 1.8-.9 2.4 0z" fill="#fff" transform="translate(-1.5 1.3) scale(.85)"/>` +
        `<path d="M19.8 16.8l2.8 4.9c.3.6-.1 1.3-.8 1.3h-5.6c-.7 0-1.1-.7-.8-1.3l2.8-4.9c.3-.6 1.3-.6 1.6 0z" fill="#fff"/>`,
    TON: `<rect width="32" height="32" fill="#0098ea"/><path d="M10.5 11.2h11c1.1 0 1.8 1.2 1.2 2.2L16 24.5 9.3 13.4c-.6-1 .1-2.2 1.2-2.2z" fill="none" stroke="#fff" stroke-width="2.2" stroke-linejoin="round"/><line x1="16" y1="11.2" x2="16" y2="24" stroke="#fff" stroke-width="2"/>`,
    DOT:
        `<rect width="32" height="32" fill="#e6007a"/>` +
        `<g fill="#fff"><ellipse cx="16" cy="8.5" rx="3.2" ry="2.1"/><ellipse cx="16" cy="23.5" rx="3.2" ry="2.1"/><ellipse cx="9.6" cy="12.2" rx="3.2" ry="2.1" transform="rotate(-60 9.6 12.2)"/><ellipse cx="22.4" cy="19.8" rx="3.2" ry="2.1" transform="rotate(-60 22.4 19.8)"/><ellipse cx="22.4" cy="12.2" rx="3.2" ry="2.1" transform="rotate(60 22.4 12.2)"/><ellipse cx="9.6" cy="19.8" rx="3.2" ry="2.1" transform="rotate(60 9.6 19.8)"/></g>`,
    BCH: `<rect width="32" height="32" fill="#0ac18e"/><text x="16" y="21" text-anchor="middle" font-family="system-ui,-apple-system,sans-serif" font-size="14" font-weight="800" fill="#fff">₿</text>`,
    TRX: `<rect width="32" height="32" fill="#eb0029"/><polygon points="9,9.5 23.5,12.5 14.5,24" fill="none" stroke="#fff" stroke-width="2.1" stroke-linejoin="round"/><line x1="9" y1="9.5" x2="17.2" y2="15.8" stroke="#fff" stroke-width="1.8"/>`,
    XLM: `<rect width="32" height="32" fill="#14181f"/><circle cx="16" cy="16" r="5.5" fill="none" stroke="#fff" stroke-width="2"/><line x1="8" y1="18.5" x2="24" y2="10.5" stroke="#fff" stroke-width="2" stroke-linecap="round"/><line x1="8" y1="21.5" x2="24" y2="13.5" stroke="#fff" stroke-width="2" stroke-linecap="round"/>`,
    UNI: `<rect width="32" height="32" fill="#ff007a"/><text x="16" y="20.5" text-anchor="middle" font-family="system-ui,-apple-system,sans-serif" font-size="11.5" font-weight="800" fill="#fff">UNI</text>`,
    SHIB: `<rect width="32" height="32" fill="#ffa409"/><text x="16" y="20.5" text-anchor="middle" font-family="system-ui,-apple-system,sans-serif" font-size="10.5" font-weight="800" fill="#fff">SHIB</text>`,
};

/**
 * A stock index's icon, read from the broker's description first, then its ticker. Major US
 * indices get distinct numbered badges; regional indices pair their numbered badge with the
 * home market's flag. The bare US entry stays last for unnamed US indices.
 */
const INDEX_MARKETS: ReadonlyArray<{ icon: string; words: RegExp; tickers: RegExp }> = [
    { icon: singleCircle('idx-100', indexBadge('100', '#1e88e5')), words: /nasdaq/, tickers: /^(NAS|NDX|NQ|USTEC|US100)/ },
    { icon: singleCircle('idx-500', indexBadge('500', '#e53935')), words: /s&p|standard and poor/, tickers: /^(US500|SPX|SP500)/ },
    { icon: singleCircle('idx-30', indexBadge('30', '#1d4ed8', '#fff', 13)), words: /dow jones/, tickers: /^(US30|DJ|WS30)/ },
    { icon: singleCircle('idx-2k', indexBadge('2K', '#059669', '#fff', 12.5)), words: /russell|small cap/, tickers: /^(US2000|RUT|RTY)/ },
    { icon: dualCircle('idx-de40', indexBadge('40', '#18181b', '#fff', 13), 'de', FLAGS.de!), words: /\bdax\b|frankfurt|german/, tickers: /^(GER|DE30|DE40|DAX)/ },
    { icon: dualCircle('idx-uk100', indexBadge('100', '#1e3a8a', '#fff', 11), 'gb', FLAGS.gb!), words: /ftse|\buk\b|britain/, tickers: /^(UK100|FTSE)/ },
    { icon: dualCircle('idx-jp225', indexBadge('225', '#dc2626', '#fff', 11), 'jp', FLAGS.jp!), words: /nikkei|japan/, tickers: /^(JPN|JP225|N225|NIK)/ },
    { icon: dualCircle('idx-hk50', indexBadge('50', '#b91c1c', '#fff', 13), 'hk', FLAGS.hk!), words: /hang seng|hong kong/, tickers: /^(HK50|HK33|HSI)/ },
    { icon: dualCircle('idx-au200', indexBadge('200', '#1e3a8a', '#fff', 11), 'au', FLAGS.au!), words: /australia|\basx\b/, tickers: /^(AUS|ASX)/ },
    { icon: dualCircle('idx-es35', indexBadge('35', '#dc2626', '#facc15', 13), 'es', FLAGS.es!), words: /ibex|spain|spanish/, tickers: /^(ESP|IBX|IBEX)/ },
    { icon: dualCircle('idx-fr40', indexBadge('40', '#1d4ed8', '#fff', 13), 'fr', FLAGS.fr!), words: /\bcac\b|france|french/, tickers: /^(FRA|F40|CAC)/ },
    { icon: dualCircle('idx-eu50', indexBadge('50', '#1e40af', '#facc15', 13), 'eu', FLAGS.eu!), words: /stoxx|europe/, tickers: /^(EU50|ESX|STOXX|SX5E)/ },
    { icon: dualCircle('idx-cn50', indexBadge('50', '#dc2626', '#facc15', 13), 'cn', FLAGS.cn!), words: /china/, tickers: /^(CHINA|CN50|A50)/ },
    { icon: singleCircle('flag-us', FLAGS.us!), words: /\bus\b/, tickers: /^US\d/ },
];

interface CommodityDef {
    key: string;
    art: string;
    words: RegExp;
    tickers: RegExp;
    /** When true, pair the commodity badge with the quote currency's flag if one is present. */
    pairQuote?: boolean;
    /** Optional fixed country flag behind the commodity (e.g. UK Brent oil). */
    backFlag?: string;
}

const COMMODITIES: ReadonlyArray<CommodityDef> = [
    { key: 'gold', art: COMMODITY_ART.gold, words: /\bgold\b/, tickers: /^(XAU|GOLD)/, pairQuote: true },
    { key: 'silver', art: COMMODITY_ART.silver, words: /\bsilver\b/, tickers: /^(XAG|SILVER)/, pairQuote: true },
    { key: 'platinum', art: COMMODITY_ART.platinum, words: /platinum/, tickers: /^(XPT|PLAT)/, pairQuote: true },
    { key: 'palladium', art: COMMODITY_ART.palladium, words: /palladium/, tickers: /^(XPD|PALL)/, pairQuote: true },
    { key: 'copper', art: COMMODITY_ART.copper, words: /copper/, tickers: /^(XCU|CUC|COPPER)/, pairQuote: true },
    { key: 'brent', art: COMMODITY_ART.oil, words: /brent/, tickers: /^(XBR|UKOIL|BRENT)/, backFlag: 'gb' },
    { key: 'oil', art: COMMODITY_ART.oil, words: /crude|\boil\b|\bwti\b/, tickers: /^(XTI|USOIL|WTI|OIL)/ },
    { key: 'gas', art: COMMODITY_ART.gas, words: /natural gas|natgas/, tickers: /^(XNG|NGAS|NATGAS|NGC|NG)/ },
];

/** Coins a ticker alone reveals, before the provider's symbol list says the type. */
const KNOWN_COINS = new Set(Object.keys(CRYPTO_ART));
/** Broker spellings of a coin, by what Zentra's coin icons call it. */
const COIN_ALIASES: Readonly<Record<string, string>> = { DOG: 'DOGE', XBT: 'BTC' };

const QUOTE_RE = /(USDT|USDC|USD|EUR|GBP|JPY|AUD|CAD|CHF|NZD|HKD|SGD|CNH)$/;

/**
 * The icon for an MT5 symbol: a dual-circle overlapping flag pair for forex (and metals paired
 * with a currency), a flat numbered or flag-paired badge for stock indices, a bullion/fuel badge
 * for commodities, and an offline vector coin for major crypto. MT5 names the same instrument
 * differently at each broker (`NAS100`, `USTEC`, `DAX40`, `F40EUR`), so the broker's own
 * description and asset type decide, with the ticker as the fallback while the symbol list has
 * not arrived. Undefined: the initials badge.
 */
export function mt5SymbolIcon(d: Pick<SymbolDescriptor, 'ticker' | 'description' | 'type'>): string | undefined {
    // Suffixes such as `.m`, `m`, `_i` or `#` mark a broker's account type, not the instrument.
    const raw = (d.ticker.match(/^[A-Za-z0-9]+/)?.[0] ?? d.ticker);
    // Trailing single lowercase broker suffix (`GBPJPYm`, `XAUUSDc`) is stripped before uppercasing.
    const ticker = (raw.length > 6 && /^[A-Z0-9]+[a-z]$/.test(raw) ? raw.slice(0, -1) : raw).toUpperCase();
    const words = (d.description ?? '').toLowerCase();
    const type = d.type ?? '';
    if (type === 'stock' || type === 'bond') return undefined;
    // No type yet, or one that says how the symbol trades rather than what it is.
    const unknown = type === '' || type === 'cfd' || type === 'futures';

    const quote = ticker.match(QUOTE_RE)?.[1];

    if (type !== 'forex' && type !== 'crypto' && type !== 'index') {
        const commodity = COMMODITIES.find((c) => c.words.test(words) || c.tickers.test(ticker));
        if (commodity) {
            if (commodity.backFlag && FLAGS[commodity.backFlag]) {
                return dualCircle(commodity.key, commodity.art, commodity.backFlag, FLAGS[commodity.backFlag]!);
            }
            const qCountry = commodity.pairQuote && quote ? CURRENCY_FLAG[quote] : undefined;
            if (qCountry && FLAGS[qCountry]) {
                return dualCircle(commodity.key, commodity.art, qCountry, FLAGS[qCountry]!);
            }
            return singleCircle(commodity.key, commodity.art);
        }
    }

    const base = quote ? ticker.slice(0, -quote.length) : ticker;
    const coinName = COIN_ALIASES[base] ?? base;
    if (type === 'crypto' || (unknown && KNOWN_COINS.has(coinName))) {
        if (!coinName) return undefined;
        const art = CRYPTO_ART[coinName];
        return art ? singleCircle(`coin-${coinName}`, art) : coinCdn(coinName);
    }

    if (type === 'index' || unknown) {
        // Only an index's description names its market: a pair's reads "Euro vs US Dollar".
        const market =
            (type === 'index' ? INDEX_MARKETS.find((m) => m.words.test(words)) : undefined) ??
            INDEX_MARKETS.find((m) => m.tickers.test(ticker));
        if (market) return market.icon;
        // A broker that names indices by their currency (`HSIHKD`, `ASXAUD`) still says where they trade.
        if (type === 'index' && quote && quote in CURRENCY_FLAG) {
            const c = CURRENCY_FLAG[quote]!;
            return FLAGS[c] ? singleCircle(`flag-${c}`, FLAGS[c]!) : undefined;
        }
    }

    const pair = /^[A-Z]{6}$/.test(ticker) ? ([ticker.slice(0, 3), ticker.slice(3)] as const) : null;
    if (pair && (type === 'forex' || (pair[0] in CURRENCY_FLAG && pair[1] in CURRENCY_FLAG))) {
        const c1 = CURRENCY_FLAG[pair[0]];
        const c2 = CURRENCY_FLAG[pair[1]];
        if (c1 && c2 && FLAGS[c1] && FLAGS[c2]) {
            return c1 === c2 ? singleCircle(`flag-${c1}`, FLAGS[c1]!) : dualCircle(c1, FLAGS[c1]!, c2, FLAGS[c2]!);
        }
        const single = c1 ?? c2;
        return single && FLAGS[single] ? singleCircle(`flag-${single}`, FLAGS[single]!) : undefined;
    }
    return undefined;
}
