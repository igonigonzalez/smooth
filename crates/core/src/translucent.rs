//! What TranslucentTB is told to do with the taskbar, read from its settings.
use crate::color::Color;
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accent {
    /// A plain colour, see-through as far as its alpha says.
    Color,
    Blur,
    Acrylic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub accent: Accent,
    pub color: Color,
    /// A thin line where the strip ends.
    pub line: bool,
}

/// What is going on at a screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scene {
    pub saver: bool,
    /// Some window is open there.
    pub window: bool,
    pub maximised: bool,
}

/// One look for each occasion. `None` inside: it leaves the taskbar as it is, so there is no strip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    desktop: Option<Look>,
    window: Option<Option<Look>>,
    maximised: Option<Option<Look>>,
    saver: Option<Option<Look>>,
}

impl Settings {
    /// `None` when it is no such file, or only half of one.
    pub fn parse(text: &str) -> Option<Settings> {
        let v: Value = serde_json::from_str(&plain(text)).ok()?;
        v.is_object().then(|| {
            let some = |key: &str, accent: &str, line: bool| {
                let v = &v[key];
                (v["enabled"] == true).then(|| look(v, accent, line))
            };
            Settings {
                desktop: look(&v["desktop_appearance"], "clear", false),
                window: some("visible_window_appearance", "clear", false),
                maximised: some("maximized_window_appearance", "acrylic", true),
                saver: some("battery_saver_appearance", "opaque", false),
            }
        })
    }
    /// The first occasion that applies and has a look of its own, in the order of TranslucentTB.
    pub fn look(&self, s: Scene) -> Option<Look> {
        let on = |yes: bool, look: Option<Option<Look>>| look.filter(|_| yes);
        on(s.saver, self.saver).or(on(s.maximised, self.maximised)).or(on(s.window || s.maximised, self.window)).unwrap_or(self.desktop)
    }
    /// Does it matter what the windows do?
    pub fn minds_windows(&self) -> bool {
        self.window.is_some() || self.maximised.is_some()
    }
}

/// `accent` and `line` are what TranslucentTB assumes when the file says nothing.
fn look(v: &Value, accent: &str, line: bool) -> Option<Look> {
    let color = v["color"].as_str().and_then(rgba).unwrap_or(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 });
    let (accent, color) = match v["accent"].as_str().unwrap_or(accent) {
        "opaque" => (Accent::Color, color.alpha(1.0)),
        "clear" => (Accent::Color, color),
        "blur" => (Accent::Blur, color),
        "acrylic" => (Accent::Acrylic, color),
        _ => return None,
    };
    Some(Look { accent, color, line: v["show_line"].as_bool().unwrap_or(line) })
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
fn rgba(s: &str) -> Option<Color> {
    let h = s.trim().strip_prefix('#')?;
    let digits: Vec<f32> = h.chars().map(|c| c.to_digit(16).map(|d| d as f32)).collect::<Option<_>>()?;
    let c: Vec<f32> = match digits.len() {
        3 | 4 => digits.iter().map(|d| d / 15.0).collect(),
        6 | 8 => digits.chunks(2).map(|d| (d[0] * 16.0 + d[1]) / 255.0).collect(),
        _ => return None,
    };
    Some(Color { r: c[0], g: c[1], b: c[2], a: c.get(3).copied().unwrap_or(1.0) })
}

/// The file may have comments and commas too many, which JSON does not know.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text.trim_start_matches('\u{feff}').chars().peekable();
    let mut quoted = false;
    while let Some(c) = rest.next() {
        match c {
            _ if quoted => {
                out.push(c);
                if c == '\\' {
                    out.extend(rest.next());
                }
                quoted = c != '"';
            }
            '"' => {
                out.push(c);
                quoted = true;
            }
            '/' if rest.peek() == Some(&'/') => while rest.next_if(|c| *c != '\n').is_some() {},
            '/' if rest.peek() == Some(&'*') => {
                rest.next();
                let mut star = false;
                for c in rest.by_ref() {
                    if star && c == '/' {
                        break;
                    }
                    star = c == '*';
                }
            }
            '}' | ']' => {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As TranslucentTB 2026 writes it, byte order mark included.
    const FILE: &str = include_str!("../tests/translucenttb.json");
    const DESKTOP: Scene = Scene { saver: false, window: false, maximised: false };

    fn with(json: &str) -> Settings {
        Settings::parse(json).unwrap()
    }

    #[test]
    fn reads_the_file_of_translucenttb() {
        assert!(FILE.starts_with('\u{feff}') && FILE.contains("//"));
        let s = with(FILE);
        assert_eq!(s.look(DESKTOP), Some(Look { accent: Accent::Color, color: Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }, line: false }));
        assert_eq!(s.look(Scene { saver: true, window: true, maximised: true }), s.look(DESKTOP), "the other occasions are switched off");
        assert!(!s.minds_windows());
    }

    #[test]
    fn the_occasions_have_an_order() {
        let s = with(
            r##"{"desktop_appearance": {"accent": "clear", "color": "#10000080"},
                "visible_window_appearance": {"enabled": true, "accent": "blur", "color": "#200000"},
                "maximized_window_appearance": {"enabled": true, "color": "#300000"},
                "battery_saver_appearance": {"enabled": true, "color": "#40000000"}}"##,
        );
        let red = |s: Option<Look>| s.map(|l| (l.accent, (l.color.r * 255.0).round() as u8, (l.color.a * 255.0).round() as u8, l.line));
        assert_eq!(red(s.look(DESKTOP)), Some((Accent::Color, 0x10, 0x80, false)));
        assert_eq!(red(s.look(Scene { window: true, ..DESKTOP })), Some((Accent::Blur, 0x20, 255, false)));
        assert_eq!(red(s.look(Scene { window: true, maximised: true, ..DESKTOP })), Some((Accent::Acrylic, 0x30, 255, true)));
        assert_eq!(red(s.look(Scene { saver: true, window: true, maximised: true })), Some((Accent::Color, 0x40, 255, false)));
        assert!(s.minds_windows());
    }

    #[test]
    fn normal_means_no_strip() {
        let s = with(r#"{"desktop_appearance": {"accent": "blur"}, "visible_window_appearance": {"enabled": true, "accent": "normal"}}"#);
        assert!(s.look(DESKTOP).is_some());
        assert_eq!(s.look(Scene { window: true, ..DESKTOP }), None);
    }

    #[test]
    fn a_missing_part_is_what_translucenttb_assumes() {
        assert_eq!(with("{}").look(Scene { window: true, maximised: true, saver: true }), Some(Look { accent: Accent::Color, color: Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }, line: false }));
    }

    #[test]
    fn half_a_file_is_none() {
        for t in ["", "\u{feff}", "[]", "nonsense", &FILE[..FILE.len() / 2]] {
            assert_eq!(Settings::parse(t), None, "{t:?}");
        }
    }

    #[test]
    fn colours_in_every_length() {
        assert_eq!(rgba("#f00"), Some(Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }));
        assert_eq!(rgba("#0f00"), Some(Color { r: 0.0, g: 1.0, b: 0.0, a: 0.0 }));
        assert_eq!(rgba("#0000ff"), Some(Color { r: 0.0, g: 0.0, b: 1.0, a: 1.0 }));
        assert_eq!(rgba("#ff0000ff"), Some(Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 }));
        for t in ["ff0000", "#", "#ff00f", "#ñandú", "#+f0000"] {
            assert_eq!(rgba(t), None, "{t}");
        }
    }

    #[test]
    fn comments_and_extra_commas() {
        let t = plain("{ /* a, **/ \"a\": \"// \\\" /* ,}\", // b\n \"b\": [1, 2,\n ], }");
        assert_eq!(serde_json::from_str::<Value>(&t).unwrap(), serde_json::json!({"a": "// \" /* ,}", "b": [1, 2]}));
        assert_eq!(plain("{} /* open"), "{} ");
    }
}
