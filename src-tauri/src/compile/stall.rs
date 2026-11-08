// SPDX-License-Identifier: GPL-3.0-or-later
//! Minuteur de blocage (CMP-11) : réarmé à chaque sortie, porté à 300 s
//! pendant une installation de paquet MiKTeX (TEX-07).

use std::time::Duration;

use tokio::time::Instant;

pub const MIKTEX_INSTALL_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Debug, Clone)]
pub struct StallTimer {
    normal: Duration,
    installing: bool,
    deadline: Instant,
}

impl StallTimer {
    pub fn new(normal: Duration) -> Self {
        Self {
            normal,
            installing: false,
            deadline: Instant::now() + normal,
        }
    }
    fn current(&self) -> Duration {
        if self.installing {
            self.normal.max(MIKTEX_INSTALL_TIMEOUT)
        } else {
            self.normal
        }
    }
    /// Sortie reçue : réarme.
    pub fn touch(&mut self) {
        self.deadline = Instant::now() + self.current();
    }
    pub fn set_installing(&mut self, on: bool) {
        self.installing = on;
        self.touch();
    }
    pub fn installing(&self) -> bool {
        self.installing
    }
    pub fn deadline(&self) -> Instant {
        self.deadline
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn install_extends() {
        let mut t = StallTimer::new(Duration::from_secs(10));
        let d1 = t.deadline();
        t.set_installing(true);
        assert!(t.deadline() >= d1 + Duration::from_secs(280));
        t.set_installing(false);
        assert!(t.deadline() <= Instant::now() + Duration::from_secs(10));
    }
}
