#[derive(Default)]
pub(crate) struct FrameGate {
    outstanding: Option<u32>,
    missed: bool,
    awaiting_snapshot: bool,
}

impl FrameGate {
    pub(crate) fn offer(&mut self, sequence: u32, full: bool) -> bool {
        if self.outstanding.is_some() {
            self.missed = true;
            return false;
        }
        if self.awaiting_snapshot && !full {
            return false;
        }
        self.awaiting_snapshot = false;
        self.outstanding = Some(sequence);
        true
    }

    pub(crate) fn acknowledge(&mut self, sequence: u32) -> bool {
        if self.outstanding != Some(sequence) {
            return false;
        }
        self.outstanding = None;
        self.awaiting_snapshot = std::mem::take(&mut self.missed);
        self.awaiting_snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::FrameGate;

    #[test]
    fn retains_only_one_outstanding_frame_and_requests_a_fresh_snapshot() {
        let mut gate = FrameGate::default();
        assert!(gate.offer(10, true));
        assert!(!gate.offer(11, false));
        assert!(!gate.offer(12, false));
        assert!(!gate.acknowledge(11));
        assert!(gate.acknowledge(10));
        assert!(!gate.acknowledge(10));
        assert!(!gate.offer(13, false));
        assert!(gate.offer(14, true));
        assert!(!gate.acknowledge(14));
        assert!(gate.offer(15, false));
    }
}
