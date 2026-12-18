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

pub struct SharedState {
    pub logs: Vec<String>,
    pub speed_history: Vec<f32>,
    pub is_running: bool,
    pub progress: f32,
    pub status_text: String,
    pub cards: CardAvailability,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            logs: vec![format!(
                "All Tests Informatical Pieces (a_t_i) v{} elindítva.",
                APP_VERSION
            )],
            speed_history: Vec::new(),
            is_running: false,
            progress: 0.0,
            status_text: "Készenlétben".to_string(),
            cards: CardAvailability::default(),
        }
    }
}

pub fn log_msg(state: &Arc<Mutex<SharedState>>, msg: impl Into<String>) {
    let text = msg.into();
    if let Ok(mut s) = state.lock() {
        s.logs.push(text);
        if s.logs.len() > 500 {
            s.logs.remove(0);
        }
    }
}
