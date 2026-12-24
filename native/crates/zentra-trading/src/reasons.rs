//! Message codes for the reasons the gate, the guards and the ticket give. The reasons are made
//! as English text; [`code`] tells which message a text is, and what was filled in, so that an
//! interface can say it in another language.

/// Id and English template; `{}` marks what is filled in.
pub const REASONS: &[(&str, &str)] = &[
    ("reason.replay", "The chart is in replay: it trades on the demo account only."),
    ("reason.offline", "MetaTrader 5 is not connected."),
    ("reason.unknown_result", "The result of this order is not known yet: check Positions and Orders."),
    ("reason.price_zero", "A price must be above zero."),
    ("reason.no_quote", "No fresh quote for {}."),
    ("reason.limits_of", "The tick value or volume limits of {} are missing."),
    ("reason.limits", "The tick value or volume limits are missing."),
    ("reason.volume", "The volume is outside the symbol's steps and limits."),
    ("reason.enter_price", "Enter the order price."),
    ("reason.wrong_side", "The order price is on the wrong side of the market."),
    ("reason.sl_below", "SL must be below the entry."),
    ("reason.sl_above", "SL must be above the entry."),
    ("reason.tp_below", "TP must be below the entry."),
    ("reason.tp_above", "TP must be above the entry."),
    ("reason.guards_unread", "The account guards could not be read."),
    ("reason.answer_unread", "The terminal's answer could not be read"),
    ("reason.size_by_risk", "Set an SL to size by risk."),
    ("reason.no_size", "Set a size."),
    ("reason.daily.reading", "Daily loss guard: reading the day's starting balance…"),
    ("reason.daily.equity", "Daily loss guard: the equity is unknown."),
    ("reason.daily.reached", "Daily loss guard: −{} today reached your {}% limit ({})."),
    ("reason.daily.stop", "Daily loss guard: set a stop loss so the order's risk is known."),
    ("reason.daily.left", "Daily loss guard: this order risks {}, but only {} of today's limit is left."),
    ("reason.stop.set", "Stop loss guard: set a stop loss."),
    ("reason.stop.balance", "Stop loss guard: the balance is unknown."),
    ("reason.stop.cap", "Stop loss guard: this order risks {}% of the balance, over your {}% cap."),
    ("reason.news.unloaded", "News guard: the news calendar could not load."),
    ("reason.news.near", "News guard: {} {} at {}. Orders open again at {}."),
    ("reason.hedge", "Hedge guard: a {} position or order is open on {}; an opposite order would hedge it."),
    ("reason.open", "Open trades guard: {} positions and orders are open, your limit is {}."),
    ("reason.rate", "Order rate guard: {} orders in the last minute. Wait {} s."),
];

/// The values in `text` if it was made from `template`.
fn fill<'a>(template: &str, text: &'a str) -> Option<Vec<&'a str>> {
    let mut parts = template.split("{}");
    let mut rest = text.strip_prefix(parts.next()?)?;
    let mut parts = parts.peekable();
    let mut values = Vec::new();
    while let Some(part) = parts.next() {
        let at = match parts.peek() {
            // The last piece ends the text.
            None => rest.strip_suffix(part)?.len(),
            Some(_) => rest.find(part)?,
        };
        values.push(&rest[..at]);
        rest = &rest[at + part.len()..];
    }
    rest.is_empty().then_some(values)
}

/// The message id of a reason and its filled-in values; none for a text from elsewhere, such as
/// the broker's own.
pub fn code(text: &str) -> Option<(&'static str, Vec<&str>)> {
    REASONS.iter().find_map(|(id, template)| fill(template, text).map(|values| (*id, values)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_reads_back_its_values() {
        for (id, template) in REASONS {
            let mut text = template.to_string();
            let mut values = Vec::new();
            while text.contains("{}") {
                let value = format!("v{}", values.len());
                text = text.replacen("{}", &value, 1);
                values.push(value);
            }
            let (found, got) = code(&text).unwrap_or_else(|| panic!("{id}"));
            assert_eq!((found, got), (*id, values.iter().map(String::as_str).collect()));
        }
        assert_eq!(code("Invalid stops (10016)"), None);
    }

    /// A reason written in these files without a code would stay English.
    #[test]
    fn the_guard_texts_in_the_source_have_codes() {
        let source = include_str!("guard.rs");
        for line in source.split("Some(").skip(1) {
            let rest = line.strip_prefix("format!(").unwrap_or(line);
            let Some(text) = rest.strip_prefix('"').and_then(|r| r.split('"').next()) else { continue };
            if !text.contains(" guard: ") {
                continue;
            }
            let mut sample = String::new();
            let mut inside = false;
            for c in text.chars() {
                match c {
                    '{' => inside = true,
                    '}' => {
                        inside = false;
                        sample.push('1');
                    }
                    c if !inside => sample.push(c),
                    _ => {}
                }
            }
            assert!(code(&sample).is_some(), "{text}");
        }
    }
}
