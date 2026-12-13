//! Play time: how long the game ran from the launcher, in all and for each real-progress save,
//! kept in `<launcher> temps de jeu.txt` beside the launcher (`total<TAB><seconds>` and
//! `partie<TAB><name><TAB><seconds>` lines). A run is counted from the game's start to its end,
//! loading included, and written every minute so a crash loses at most that.

use std::path::Path;

/// The times read from the file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Times {
    pub total: u64,
    /// Seconds for each real-progress save, by name.
    pub saves: Vec<(String, u64)>,
}

impl Times {
    pub fn parse(text: &str) -> Self {
        let mut t = Times::default();
        for line in text.lines() {
            let parts: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
            match parts.as_slice() {
                ["total", n] => t.total = n.trim().parse().unwrap_or(t.total),
                ["partie", name, n] if !name.is_empty() => {
                    if let Ok(n) = n.trim().parse() {
                        t.add_save(name, n);
                    }
                }
                _ => {}
            }
        }
        t
    }

    pub fn render(&self) -> String {
        let mut out = format!("total\t{}\r\n", self.total);
        for (name, n) in &self.saves {
            out.push_str(&format!("partie\t{name}\t{n}\r\n"));
        }
        out
    }

    fn add_save(&mut self, name: &str, secs: u64) {
        match self.saves.iter_mut().find(|(n, _)| n == name) {
            Some((_, n)) => *n = n.saturating_add(secs),
            None => self.saves.push((name.to_owned(), secs)),
        }
    }

    /// `secs` more of play, for `save` too when a real-progress save was in the game.
    pub fn add(&mut self, save: Option<&str>, secs: u64) {
        self.total = self.total.saturating_add(secs);
        if let Some(name) = save.filter(|n| !n.is_empty() && !n.contains(['\t', '\r', '\n'])) {
            self.add_save(name, secs);
        }
    }

    pub fn of_save(&self, name: &str) -> u64 {
        self.saves.iter().find(|(n, _)| n == name).map_or(0, |(_, n)| *n)
    }
}

pub fn read(file: &Path) -> Times {
    Times::parse(&std::fs::read_to_string(file).unwrap_or_default())
}

/// Adds `secs` to the file (written whole through a temporary file, so a crash never leaves it half).
pub fn add(file: &Path, save: Option<&str>, secs: u64) -> std::io::Result<()> {
    if secs == 0 {
        return Ok(());
    }
    let mut t = read(file);
    t.add(save, secs);
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, t.render())?;
    std::fs::rename(&tmp, file)
}

/// `2 h 05`, `45 min`, `0 min`.
pub fn hours(secs: u64) -> String {
    let m = secs / 60;
    if m < 60 { format!("{m} min") } else { format!("{} h {:02}", m / 60, m % 60) }
}

/// Counts one run: `running` waits up to a minute and says whether the game still runs; the time
/// is added to `file` after each wait.
pub fn count(file: &Path, save: Option<&str>, mut running: impl FnMut() -> bool) {
    let mut last = std::time::Instant::now();
    let mut carry = 0u128;
    loop {
        let alive = running();
        let now = std::time::Instant::now();
        carry += now.duration_since(last).as_millis();
        last = now;
        let secs = (carry / 1000) as u64;
        carry %= 1000;
        let _ = add(file, save, secs);
        if !alive {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_adds_and_writes() {
        let mut t = Times::parse("total\t3600\r\npartie\tPartie 2\t1800\r\njunk\r\npartie\t\t5\r\n");
        assert_eq!(t, Times { total: 3600, saves: vec![("Partie 2".into(), 1800)] });
        t.add(Some("Partie 2"), 60);
        t.add(Some("Partie 3"), 30);
        t.add(None, 10);
        assert_eq!(t.total, 3700);
        assert_eq!(t.of_save("Partie 2"), 1860);
        assert_eq!(t.of_save("Partie 3"), 30);
        assert_eq!(t.of_save("Partie 9"), 0);
        assert_eq!(Times::parse(&t.render()), t);
    }

    #[test]
    fn shown_as_hours() {
        assert_eq!(hours(0), "0 min");
        assert_eq!(hours(59 * 60 + 59), "59 min");
        assert_eq!(hours(3600 + 5 * 60), "1 h 05");
        assert_eq!(hours(125 * 3600), "125 h 00");
    }

    #[test]
    fn a_run_is_counted_into_the_file() {
        let file = std::env::temp_dir().join(format!("vta-vi-playtime-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let mut looks = 0;
        count(&file, Some("Partie 2"), || {
            looks += 1;
            std::thread::sleep(std::time::Duration::from_millis(700));
            looks < 3
        });
        let t = read(&file);
        assert_eq!(t.total, 2);
        assert_eq!(t.of_save("Partie 2"), 2);
        let _ = std::fs::remove_file(&file);
    }
}
