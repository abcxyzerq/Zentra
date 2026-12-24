//! The badge of an instrument: overlapping flags for a pair, a metal, fuel or coin, a numbered
//! disc for a stock index, and otherwise the first letters of its name.

use iced::alignment::Vertical;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Text, gradient};
use iced::{Color, Element, Point, Rectangle, Renderer, Theme, mouse};

#[path = "symbol_badges.rs"]
mod art;

/// `0xRRGGBBAA`.
#[derive(Debug, Clone, Copy)]
pub enum Paint {
    Flat(u32),
    /// From one corner of the box to the other: down when the flag is set, else up.
    Fade(bool, u32, u32),
}

#[derive(Debug)]
pub struct Badge {
    fills: &'static [(Paint, &'static [(f32, f32)])],
    /// The word, its middle, its baseline, its size and its colour.
    text: Option<(&'static str, f32, f32, f32, u32)>,
}

/// What the broker says of a symbol.
#[derive(Debug, Clone, Copy, Default)]
pub struct About<'a> {
    pub description: &'a str,
    /// `forex`, `index`, `crypto`, `stock` and so on; empty while unknown.
    pub kind: &'a str,
}

type Found = (&'static Badge, Option<&'static Badge>);

const QUOTES: [&str; 13] = ["USDT", "USDC", "USD", "EUR", "GBP", "JPY", "AUD", "CAD", "CHF", "NZD", "HKD", "SGD", "CNH"];

/// A badge with the words of a description and the beginnings of a ticker that call for it. A
/// word with a leading `=` stands alone, any other may be part of a longer one.
struct Market(Found, &'static [&'static str], &'static [&'static str]);

const INDICES: [Market; 14] = [
    Market((&art::IDX_100, None), &["nasdaq"], &["NAS", "NDX", "NQ", "USTEC", "US100"]),
    Market((&art::IDX_500, None), &["s&p", "standard and poor"], &["US500", "SPX", "SP500"]),
    Market((&art::IDX_30, None), &["dow jones"], &["US30", "DJ", "WS30"]),
    Market((&art::IDX_2K, None), &["russell", "small cap"], &["US2000", "RUT", "RTY"]),
    Market((&art::IDX_DE40, Some(&art::DE)), &["=dax", "frankfurt", "german"], &["GER", "DE30", "DE40", "DAX"]),
    Market((&art::IDX_UK100, Some(&art::GB)), &["ftse", "=uk", "britain"], &["UK100", "FTSE"]),
    Market((&art::IDX_JP225, Some(&art::JP)), &["nikkei", "japan"], &["JPN", "JP225", "N225", "NIK"]),
    Market((&art::IDX_HK50, Some(&art::HK)), &["hang seng", "hong kong"], &["HK50", "HK33", "HSI"]),
    Market((&art::IDX_AU200, Some(&art::AU)), &["australia", "=asx"], &["AUS", "ASX"]),
    Market((&art::IDX_ES35, Some(&art::ES)), &["ibex", "spain", "spanish"], &["ESP", "IBX", "IBEX"]),
    Market((&art::IDX_FR40, Some(&art::FR)), &["=cac", "france", "french"], &["FRA", "F40", "CAC"]),
    Market((&art::IDX_EU50, Some(&art::EU)), &["stoxx", "europe"], &["EU50", "ESX", "STOXX", "SX5E"]),
    Market((&art::IDX_CN50, Some(&art::CN)), &["china"], &["CHINA", "CN50", "A50"]),
    Market((&art::US, None), &["=us"], &["US0", "US1", "US2", "US3", "US4", "US5", "US6", "US7", "US8", "US9"]),
];

/// The first five are priced against a currency, whose flag stands behind them.
const GOODS: [Market; 8] = [
    Market((&art::GOLD, None), &["=gold"], &["XAU", "GOLD"]),
    Market((&art::SILVER, None), &["=silver"], &["XAG", "SILVER"]),
    Market((&art::PLATINUM, None), &["platinum"], &["XPT", "PLAT"]),
    Market((&art::PALLADIUM, None), &["palladium"], &["XPD", "PALL"]),
    Market((&art::COPPER, None), &["copper"], &["XCU", "CUC", "COPPER"]),
    Market((&art::OIL, Some(&art::GB)), &["brent"], &["XBR", "UKOIL", "BRENT"]),
    Market((&art::OIL, None), &["crude", "=oil", "=wti"], &["XTI", "USOIL", "WTI", "OIL"]),
    Market((&art::GAS, None), &["natural gas", "natgas"], &["XNG", "NGAS", "NATGAS", "NGC", "NG"]),
];

fn says(text: &str, words: &[&str]) -> bool {
    let alone = |word: &str| text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').any(|w| w == word);
    words.iter().any(|w| w.strip_prefix('=').map_or_else(|| text.contains(w), alone))
}

fn starts(ticker: &str, list: &[&str]) -> bool {
    list.iter().any(|t| ticker.starts_with(t))
}

fn find(symbol: &str, about: About) -> Option<Found> {
    // What follows the name marks the broker's kind of account, not the instrument.
    let raw = symbol.split(|c: char| !c.is_ascii_alphanumeric()).find(|s| !s.is_empty()).unwrap_or("");
    let last_small = raw.len() > 6 && raw.ends_with(|c: char| c.is_ascii_lowercase());
    let suffixed = last_small && raw[..raw.len() - 1].chars().all(|c| !c.is_ascii_lowercase());
    let ticker = (if suffixed { &raw[..raw.len() - 1] } else { raw }).to_ascii_uppercase();
    let words = about.description.to_lowercase();
    if matches!(about.kind, "stock" | "bond") {
        return None;
    }
    let unknown = matches!(about.kind, "" | "cfd" | "futures");
    let quote = QUOTES.into_iter().find(|q| ticker.ends_with(q));
    if !matches!(about.kind, "forex" | "crypto" | "index")
        && let Some(at) = GOODS.iter().position(|m| says(&words, m.1) || starts(&ticker, m.2))
    {
        let (front, back) = GOODS[at].0;
        return Some((front, back.or_else(|| quote.filter(|_| at < 5).and_then(art::flag))));
    }
    let base = quote.map_or(ticker.as_str(), |q| &ticker[..ticker.len() - q.len()]);
    let coin = art::coin(match base {
        "DOG" => "DOGE",
        "XBT" => "BTC",
        other => other,
    });
    if about.kind == "crypto" || (unknown && coin.is_some()) {
        return coin.map(|c| (c, None));
    }
    if about.kind == "index" || unknown {
        let index = about.kind == "index";
        // Only an index's description names its market: a pair's reads "Euro vs US Dollar".
        let named = INDICES.iter().filter(|_| index).find(|m| says(&words, m.1));
        if let Some(market) = named.or_else(|| INDICES.iter().find(|m| starts(&ticker, m.2))) {
            return Some(market.0);
        }
        if index && let Some(q) = quote {
            return art::flag(q).map(|f| (f, None));
        }
    }
    if ticker.len() != 6 || !ticker.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    match (art::flag(&ticker[..3]), art::flag(&ticker[3..])) {
        (Some(a), Some(b)) if std::ptr::eq(a, b) => Some((a, None)),
        (Some(a), Some(b)) => Some((a, Some(b))),
        (one, other) if about.kind == "forex" => one.or(other).map(|f| (f, None)),
        _ => None,
    }
}

/// The two letters of a symbol without a badge, and the colour behind them.
fn initials(symbol: &str, about: About) -> (String, u32) {
    const COLOURS: [u32; 8] = [0x2962ffff, 0x089981ff, 0xf23645ff, 0xff9800ff, 0x7e57c2ff, 0x26a69aff, 0x5b9cf6ff, 0xe573b5ff];
    let name = about.description.split('/').next().map(str::trim).filter(|s| !s.is_empty()).unwrap_or(symbol);
    let letters: String = name.chars().filter(char::is_ascii_alphanumeric).take(2).collect();
    let hash = symbol.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    (if letters.is_empty() { "?".into() } else { letters.to_uppercase() }, COLOURS[hash as usize % COLOURS.len()])
}

struct Icon {
    symbol: String,
    description: String,
    kind: String,
    /// Shows between the two discs of a pair.
    ground: Color,
}

fn rgba(v: u32) -> Color {
    let [r, g, b, a] = v.to_be_bytes();
    Color::from_rgba8(r, g, b, f32::from(a) / 255.0)
}

fn paint(frame: &mut Frame, badge: &Badge, at: Point, k: f32) {
    let to = |x: f32, y: f32| Point::new(at.x + x * k, at.y + y * k);
    for (paint, points) in badge.fills {
        let path = Path::new(|b| {
            b.move_to(to(points[0].0, points[0].1));
            for p in &points[1..] {
                b.line_to(to(p.0, p.1));
            }
            b.close();
        });
        match *paint {
            Paint::Flat(color) => frame.fill(&path, rgba(color)),
            Paint::Fade(down, from, until) => {
                let (a, b) = if down { (0.0, 32.0) } else { (32.0, 0.0) };
                let fade = gradient::Linear::new(to(0.0, a), to(32.0, b)).add_stop(0.0, rgba(from)).add_stop(1.0, rgba(until));
                frame.fill(&path, canvas::Fill::from(canvas::Gradient::Linear(fade)));
            }
        }
    }
    if let Some((word, x, y, size, color)) = badge.text {
        write(frame, word, to(x, y - size * 0.36), size * k, rgba(color));
    }
}

fn write(frame: &mut Frame, word: &str, at: Point, size: f32, color: Color) {
    frame.fill_text(Text {
        content: word.to_string(),
        position: at,
        color,
        size: size.into(),
        font: zentra_chart::weight(zentra_chart::SANS, iced::font::Weight::Bold),
        align_x: iced::advanced::text::Alignment::Center,
        align_y: Vertical::Center,
        ..Text::default()
    });
}

impl<Message> canvas::Program<Message> for Icon {
    type State = ();

    fn draw(&self, _: &(), renderer: &Renderer, _: &Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let k = bounds.width / 32.0;
        let about = About { description: &self.description, kind: &self.kind };
        match find(&self.symbol, about) {
            Some((badge, None)) => paint(&mut frame, badge, Point::new(0.5 * k, 0.5 * k), k * 15.5 / 16.0),
            Some((front, Some(back))) => {
                let small = k * 0.656_25;
                paint(&mut frame, back, Point::new(10.5 * k, 0.5 * k), small);
                frame.fill(&Path::circle(Point::new(11.0 * k, 21.0 * k), 12.3 * k), self.ground);
                paint(&mut frame, front, Point::new(0.5 * k, 10.5 * k), small);
            }
            None => {
                let (letters, color) = initials(&self.symbol, about);
                let middle = Point::new(16.0 * k, 16.0 * k);
                frame.fill(&Path::circle(middle, 16.0 * k), rgba(color));
                write(&mut frame, &letters, middle, 14.0 * k, Color::WHITE);
            }
        }
        vec![frame.into_geometry()]
    }
}

/// `ground` separates the two discs of a pair.
pub fn symbol_icon<'a, Message: 'a>(symbol: &str, about: About, ground: Color, size: f32) -> Element<'a, Message> {
    Canvas::new(Icon { symbol: symbol.into(), description: about.description.into(), kind: about.kind.into(), ground }).width(size).height(size).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(symbol: &str, description: &str, kind: &str, front: &Badge, back: Option<&Badge>) {
        let found = find(symbol, About { description, kind }).unwrap_or_else(|| panic!("no badge for {symbol}"));
        assert!(std::ptr::eq(found.0, front) && found.1.map(std::ptr::from_ref) == back.map(std::ptr::from_ref), "{symbol}");
    }

    #[test]
    fn a_symbol_finds_its_badge() {
        is("NAS100", "US Tech 100 Index", "index", &art::US, None);
        is("NAS100", "", "", &art::IDX_100, None);
        is("DAX40.m", "", "", &art::IDX_DE40, Some(&art::DE));
        is("GBPJPYm", "", "", &art::GB, Some(&art::JP));
        is("XAUUSD", "Gold Spot vs US Dollar", "", &art::GOLD, Some(&art::US));
        is("BTCUSD", "", "", &art::COIN_BTC, None);
        is("EURUSD", "Euro vs US Dollar", "forex", &art::EU, Some(&art::US));
        assert!(find("AAPL", About { description: "Apple", kind: "stock" }).is_none());
        assert_eq!(initials("AAPL", About::default()).0, "AA");
    }
}
