//! How much news waits in an app: what it says itself, or else its notifications nobody has looked at.
use crate::toast::{attr, end_of_tag};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Count(u32),
    /// Something is new, but the app does not say how much.
    Some,
}
impl Badge {
    /// What fits on an icon.
    pub fn label(self) -> String {
        match self {
            Badge::Count(n) if n > 99 => "99+".into(),
            Badge::Count(n) => n.to_string(),
            Badge::Some => String::new(),
        }
    }
    pub fn and(self, o: Badge) -> Badge {
        match (self, o) {
            (Badge::Count(a), Badge::Count(b)) => Badge::Count(a.saturating_add(b)),
            (Badge::Count(n), _) | (_, Badge::Count(n)) => Badge::Count(n),
            _ => Badge::Some,
        }
    }
}

/// The number an app has set for itself, from `<badge value="3"/>`. Instead of a number there can be the name of a
/// picture. Most of those tell what the app is doing, which is no news.
pub fn parse(xml: &str) -> Option<Badge> {
    let rest = &xml[xml.find("<badge")? + 6..];
    let value = attr(&rest[..end_of_tag(rest)?], "value")?;
    match value.trim().parse::<u32>() {
        Ok(0) => None,
        Ok(n) => Some(Badge::Count(n)),
        Err(_) => ["alert", "alarm", "attention", "error", "newMessage"].iter().any(|g| value.trim().eq_ignore_ascii_case(g)).then_some(Badge::Some),
    }
}

/// What an app last said about itself, and when, in seconds since 1970.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub sender: String,
    pub badge: Option<Badge>,
    pub at: i64,
}

/// Up to when the notifications of each sender have been seen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Seen(BTreeMap<String, i64>);
impl Seen {
    /// Whether that is news.
    pub fn see(&mut self, sender: &str, at: i64) -> bool {
        if self.has(sender, at) {
            return false;
        }
        self.0.insert(sender.into(), at);
        true
    }
    pub fn has(&self, sender: &str, at: i64) -> bool {
        self.0.get(sender).is_some_and(|t| *t >= at)
    }
    /// Forget those without any notification left. Whether there were such.
    pub fn keep(&mut self, there: impl Fn(&str) -> bool) -> bool {
        let n = self.0.len();
        self.0.retain(|s, _| there(s));
        self.0.len() != n
    }
}

/// By app, for those with news. `notes` are the app, the sender and the time of each notification. An app that says
/// that nothing waits is believed for what came until then; many say so once and never count.
pub fn tally<'a>(notes: impl IntoIterator<Item = (String, &'a str, i64)>, own: impl IntoIterator<Item = (String, &'a Own)>, seen: &Seen) -> HashMap<String, Badge> {
    let own: HashMap<String, &Own> = own.into_iter().collect();
    let mut out: HashMap<String, Badge> = own.iter().filter_map(|(app, o)| Some((app.clone(), o.badge?))).collect();
    for (app, sender, at) in notes {
        if seen.has(sender, at) || own.get(&app).is_some_and(|o| o.badge.is_some() || o.at >= at) {
            continue;
        }
        out.entry(app).and_modify(|b| *b = b.and(Badge::Count(1))).or_insert(Badge::Count(1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_what_apps_say() {
        assert_eq!(parse(r#"<badge value="0"/>"#), None);
        assert_eq!(parse(r#"<?xml version="1.0"?><badge version='1' value='12'></badge>"#), Some(Badge::Count(12)));
        assert_eq!(parse(r#"<badge value="newMessage"/>"#), Some(Badge::Some));
        for none in ["", "<badge", "<badge/>", r#"<badge value="none"/>"#, r#"<badge value="playing"/>"#, r#"<badge value="-1"/>"#, r#"<tile value="3"/>"#] {
            assert_eq!(parse(none), None, "{none}");
        }
    }
    #[test]
    fn a_number_stays_short() {
        assert_eq!([Badge::Count(7), Badge::Count(99), Badge::Count(100), Badge::Some].map(Badge::label), ["7", "99", "99+", ""]);
        assert_eq!(Badge::Some.and(Badge::Count(2)).and(Badge::Count(3)), Badge::Count(5));
    }
    fn count(notes: &[(&'static str, i64)], own: &[Own], seen: &Seen) -> Vec<(String, Badge)> {
        // Every sender is an app of the same name in capitals.
        let mut v: Vec<_> = tally(notes.iter().map(|n| (n.0.to_uppercase(), n.0, n.1)), own.iter().map(|o| (o.sender.to_uppercase(), o)), seen).into_iter().collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }
    #[test]
    fn notifications_count_until_they_are_seen() {
        let mut seen = Seen::default();
        let notes = [("chat", 10), ("chat", 20), ("mail", 15)];
        assert_eq!(count(&notes, &[], &seen), [("CHAT".into(), Badge::Count(2)), ("MAIL".into(), Badge::Count(1))]);
        assert!(seen.see("chat", 20) && !seen.see("chat", 10), "older ones are seen with the newest");
        assert_eq!(count(&notes, &[], &seen), [("MAIL".into(), Badge::Count(1))]);
        assert_eq!(count(&[("chat", 20), ("chat", 21)], &[], &seen), [("CHAT".into(), Badge::Count(1))]);
        assert!(seen.keep(|s| s == "mail") && !seen.keep(|_| true));
        assert!(!seen.has("chat", 10));
    }
    #[test]
    fn an_app_knows_best() {
        let own = |badge, at| [Own { sender: "chat".into(), badge, at }];
        let notes = [("chat", 10), ("chat", 20)];
        assert_eq!(count(&notes, &own(Some(Badge::Count(7)), 5), &Seen::default()), [("CHAT".into(), Badge::Count(7))]);
        assert_eq!(count(&[], &own(Some(Badge::Some), 5), &Seen::default()), [("CHAT".into(), Badge::Some)]);
        assert_eq!(count(&notes, &own(None, 20), &Seen::default()), [], "read elsewhere");
        assert_eq!(count(&notes, &own(None, 10), &Seen::default()), [("CHAT".into(), Badge::Count(1))], "came after it");
    }
}
