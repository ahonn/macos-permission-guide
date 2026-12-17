//! What the host reports about its grant.

/// The state of the grant, as the host's check reports it on each tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    /// The app is not in the list, or is switched off.
    Missing,
    /// The app is in the list but does not cover what the host needs, such as
    /// "Choose Apps" without an app the host must control.
    Partial,
    /// The host has the access it needs.
    Granted,
    /// macOS recorded the grant, but this process keeps the answer it got at
    /// launch, so the host must relaunch to use it.
    NeedsRestart,
}

impl Grant {
    /// Whether the guide has nothing left to show.
    pub fn is_done(&self) -> bool {
        matches!(self, Grant::Granted | Grant::NeedsRestart)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_ends_the_guide() {
        assert!(Grant::Granted.is_done());
        assert!(Grant::NeedsRestart.is_done());
        assert!(!Grant::Partial.is_done());
        assert!(!Grant::Missing.is_done());
    }
}
