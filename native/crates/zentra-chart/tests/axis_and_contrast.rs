use zentra_chart::{BarTimes, time_ticks};

const H: i64 = 3_600_000;

#[test]
fn time_marks_stand_on_round_times_of_the_zone() {
    // 2025-02-09 00:00 UTC, hourly bars.
    let first = 1_739_059_200_000;
    let bars = BarTimes { count: 300, span: H, at: |i: usize| first + i as i64 * H };
    let marks = |left: f64, right: f64, zone: &str| time_ticks(&bars, left, right, 8, zone).into_iter().map(|t| (t.index, t.label, t.major)).collect::<Vec<_>>();
    // Two days: every six hours, and the date in place of midnight.
    let two = marks(0.0, 48.0, "Etc/UTC");
    let labels: Vec<&str> = two.iter().map(|t| t.1.as_str()).collect();
    assert_eq!(labels, ["Feb 9", "06:00", "12:00", "18:00", "Feb 10", "06:00", "12:00", "18:00", "Feb 11"]);
    assert!(two.iter().all(|t| t.2 == t.1.starts_with("Feb")));
    // Midnight in New York is 05:00 UTC.
    assert!(marks(0.0, 48.0, "America/New_York").contains(&(5.0, "Feb 9".into(), true)));
    // No marks in the empty past.
    assert!(marks(-20.0, 28.0, "Etc/UTC").iter().all(|t| t.0 >= 0.0));
}

/// A chart's own ground under every theme: its texts and marks stay readable.
#[test]
fn a_chosen_background_never_hides_the_text_on_it() {
    let hex = |s: &str| zentra_chart::parse_hex_color(s, iced::Color::TRANSPARENT);
    for theme in zentra_chart::LOOKS {
        for ground in ["#e6e6e6", "#ffffff", "#000000", "#131722", "#f5e6c8", "#1e3a5f"] {
            let p = zentra_chart::ChartPalette::of(theme).on_background(Some(hex(ground)), None);
            for (name, ink) in [("text", p.text), ("muted", p.text_muted), ("bright", p.bright), ("up", p.readable(p.bull)), ("down", p.readable(p.bear))] {
                let c = zentra_chart::contrast(ink, p.bg);
                assert!(c >= 3.0, "{theme} on {ground}: {name} {c:.2}");
            }
        }
    }
}

/// The looks made for this app keep their own inks readable; the others copy today's.
#[test]
fn each_new_look_reads_on_its_own_ground() {
    use zentra_chart::contrast;
    for id in ["halo-dark", "halo-light", "pastel-dark"] {
        let p = zentra_chart::ChartPalette::of(id);
        assert_ne!(p, zentra_chart::ChartPalette::dark(), "{id} is a look of its own");
        for (name, ink, ground, least) in [
            ("text", p.text, p.bg, 4.5),
            ("muted", p.text_muted, p.bg, 4.5),
            ("gain", p.up_text, p.bg, 4.5),
            ("loss", p.down_text, p.bg, 4.5),
            ("muted on a panel", p.text_muted, p.surface, 4.5),
            ("gain on a panel", p.up_text, p.surface, 4.5),
            ("loss on a panel", p.down_text, p.surface, 4.5),
            ("muted on a menu", p.text_muted, p.elevated, 4.5),
            ("up candle", p.bull, p.bg, 3.0),
            ("down candle", p.bear, p.bg, 3.0),
            ("Buy", p.buy_fg, p.buy_bg, 4.5),
            ("Sell", p.sell_fg, p.sell_bg, 4.5),
            ("Buy on the bar", p.bar_buy_fg, p.bar_buy, 4.5),
            ("Sell on the bar", p.bar_sell_fg, p.bar_sell, 4.5),
            ("header", p.frame_muted, p.frame, 4.5),
        ] {
            let c = contrast(ink, ground);
            assert!(c >= least, "{id}: {name} {c:.2}");
        }
    }
}
