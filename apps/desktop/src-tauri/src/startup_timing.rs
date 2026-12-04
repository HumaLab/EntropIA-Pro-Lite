//! How long each phase of `setup()` held the main thread, as one log line.
//!
//! Every millisecond `setup()` spends is a millisecond the startup window cannot
//! paint: the event loop that draws it only starts once `setup()` returns. Past
//! about five seconds Windows also replaces the window with a white "Not
//! responding" ghost. This line is how a slow startup on someone's machine
//! says which phase to move off that thread.

use std::time::{Duration, Instant};

pub struct StartupPhases {
    started: Instant,
    last: Instant,
    phases: Vec<(&'static str, Duration)>,
}

impl StartupPhases {
    pub fn start() -> Self {
        let now = Instant::now();
        Self {
            started: now,
            last: now,
            phases: Vec::new(),
        }
    }

    /// Closes the phase that ran since the previous mark under `name`.
    pub fn mark(&mut self, name: &'static str) {
        let now = Instant::now();
        self.phases.push((name, now - self.last));
        self.last = now;
    }

    pub fn summary(&self) -> String {
        summary_line(&self.phases, self.last - self.started)
    }
}

fn summary_line(phases: &[(&'static str, Duration)], total: Duration) -> String {
    let mut line = String::from("Arranque (hilo principal):");
    for (name, took) in phases {
        line.push_str(&format!(" {name} {} ms ·", took.as_millis()));
    }
    line.push_str(&format!(" total {} ms", total.as_millis()));
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_summary_lists_each_phase_in_order_then_the_total() {
        let line = summary_line(
            &[
                ("base", Duration::from_millis(450)),
                ("colas", Duration::from_millis(3300)),
            ],
            Duration::from_millis(3750),
        );
        assert_eq!(
            line,
            "Arranque (hilo principal): base 450 ms · colas 3300 ms · total 3750 ms"
        );
    }

    #[test]
    fn marks_split_the_elapsed_time_without_gaps() {
        let mut phases = StartupPhases::start();
        std::thread::sleep(Duration::from_millis(5));
        phases.mark("a");
        phases.mark("b");
        let sum: Duration = phases.phases.iter().map(|(_, took)| *took).sum();
        assert_eq!(sum, phases.last - phases.started);
        assert_eq!(
            phases
                .phases
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>(),
            ["a", "b"]
        );
    }
}
