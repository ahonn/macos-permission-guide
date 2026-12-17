//! What the host reports about its grant, and how much access it needs.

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

/// How much of System & App Protection Override the host needs. The card
/// names the choice the user must make in the sheet that follows the + button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// "Choose Apps" is enough when it includes these bundle identifiers.
    /// "Override System Protections" also works.
    Apps(Vec<String>),
    /// Only "Override System Protections" works, for example because the host
    /// posts input events, which cannot be limited to chosen apps.
    AllApps,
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
