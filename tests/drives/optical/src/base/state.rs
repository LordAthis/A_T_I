use crate::base::APP_VERSION;
use std::sync::{Arc, Mutex};

#[derive(Default, Clone)]
pub struct CardAvailability {
    pub scanned: bool,
    pub has_lpt: bool,
    pub has_com: bool,
    pub has_sata_sas_m2: bool,
    pub has_optical_nic: bool,
    pub details: Vec<String>,
}

/// Egy naplósor; a `run` azonosítja, melyik teszt-futtatáshoz tartozik (0 = indítás / nem teszthez kötött).
#[derive(Clone, Debug, PartialEq)]
pub struct LogLine {
    pub run: u32,
    pub text: String,
}

/// Egy teszt-futtatás: melyik fülről (modulról) indult és mi a neve.
#[derive(Clone, Debug, PartialEq)]
pub struct RunInfo {
    pub id: u32,
    pub tab: usize,
    pub name: String,
}

const MAX_LOG_LINES: usize = 5000;
const MAX_RUNS: usize = 500;

pub struct SharedState {
    pub logs: Vec<LogLine>,
    pub runs: Vec<RunInfo>,
    pub current_run: u32,
    pub speed_history: Vec<f32>,
    pub is_running: bool,
    pub progress: f32,
    pub status_text: String,
    pub cards: CardAvailability,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            logs: vec![LogLine {
                run: 0,
                text: format!(
                    "All Tests Informatical Pieces (a_t_i) v{} elindítva.",
                    APP_VERSION
                ),
            }],
            runs: Vec::new(),
            current_run: 0,
            speed_history: Vec::new(),
            is_running: false,
            progress: 0.0,
            status_text: "Készenlétben".to_string(),
            cards: CardAvailability::default(),
        }
    }
}

impl SharedState {
    /// Új futtatás kezdete: növeli a futtatás-azonosítót és megjegyzi, melyik fülről indult.
    pub fn begin_run(&mut self, tab: usize, name: &str) -> u32 {
        self.current_run += 1;
        let id = self.current_run;
        self.runs.push(RunInfo {
            id,
            tab,
            name: name.to_string(),
        });
        if self.runs.len() > MAX_RUNS {
            self.runs.remove(0);
        }
        self.push_line(format!("\n>>> INDÍTÁS: {} <<<", name));
        id
    }

    pub fn push_line(&mut self, text: String) {
        let run = self.current_run;
        self.logs.push(LogLine { run, text });
        if self.logs.len() > MAX_LOG_LINES {
            let excess = self.logs.len() - MAX_LOG_LINES;
            self.logs.drain(0..excess);
        }
    }

    /// A megjelenítendő naplósorok. `all == true`: minden; különben az adott fülhöz tartozó utolsó futtatás sorai.
    pub fn visible_logs(&self, all: bool, tab: usize) -> Vec<String> {
        if all {
            return self.logs.iter().map(|l| l.text.clone()).collect();
        }
        match self.runs.iter().rev().find(|r| r.tab == tab) {
            Some(run) => self
                .logs
                .iter()
                .filter(|l| l.run == run.id)
                .map(|l| l.text.clone())
                .collect(),
            None => Vec::new(),
        }
    }

    pub fn all_log_text(&self) -> Vec<String> {
        self.logs.iter().map(|l| l.text.clone()).collect()
    }
}

pub fn log_msg(state: &Arc<Mutex<SharedState>>, msg: impl Into<String>) {
    let text = msg.into();
    if let Ok(mut s) = state.lock() {
        s.push_line(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_filter_shows_only_last_run_of_tab() {
        let mut s = SharedState::default();
        s.begin_run(0, "első");
        s.push_line("a".into());
        s.begin_run(1, "másik fül");
        s.push_line("b".into());
        s.begin_run(0, "második");
        s.push_line("c".into());
        let tab0 = s.visible_logs(false, 0);
        assert!(tab0.iter().any(|l| l == "c"));
        assert!(!tab0.iter().any(|l| l == "a" || l == "b"));
        let tab1 = s.visible_logs(false, 1);
        assert!(tab1.iter().any(|l| l == "b"));
        assert!(s.visible_logs(false, 5).is_empty());
        assert!(s.visible_logs(true, 5).len() >= 7);
    }

    #[test]
    fn log_is_capped() {
        let mut s = SharedState::default();
        for i in 0..(MAX_LOG_LINES + 100) {
            s.push_line(i.to_string());
        }
        assert_eq!(s.logs.len(), MAX_LOG_LINES);
        assert_eq!(
            s.logs.last().unwrap().text,
            (MAX_LOG_LINES + 99).to_string()
        );
    }
}
