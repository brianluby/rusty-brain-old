//! Observation buffer for deferred commit batching.

/// Maximum number of observations before auto-flush.
const MAX_BUFFER_COUNT: usize = 500;

/// Maximum byte size of buffered content before auto-flush (10 MB).
const MAX_BUFFER_BYTES: usize = 10 * 1024 * 1024;

/// Tracks buffered observations for deferred commit.
///
/// Does not own observation data — that lives in the backend after `put()`.
/// Only tracks count and approximate byte size for threshold decisions.
pub(crate) struct ObservationBuffer {
    count: usize,
    byte_size: usize,
}

impl ObservationBuffer {
    /// Creates an empty buffer.
    pub fn new() -> Self {
        Self {
            count: 0,
            byte_size: 0,
        }
    }

    /// Records that an observation of `size` bytes was put to the backend.
    pub fn push(&mut self, size: usize) {
        self.count = self.count.saturating_add(1);
        self.byte_size = self.byte_size.saturating_add(size);
    }

    /// Returns true if count >= 500 or `byte_size` >= 10 MB.
    pub fn should_flush(&self) -> bool {
        self.count >= MAX_BUFFER_COUNT || self.byte_size >= MAX_BUFFER_BYTES
    }

    /// Returns true if count == 0.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Returns the number of buffered observations.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Returns the approximate byte size of buffered content.
    pub fn byte_size(&self) -> usize {
        self.byte_size
    }

    /// Resets count and `byte_size` to zero.
    pub fn clear(&mut self) {
        self.count = 0;
        self.byte_size = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_buffer_is_empty() {
        let buf = ObservationBuffer::new();
        assert!(buf.is_empty());
        assert_eq!(buf.len(), 0);
        assert!(!buf.should_flush());
    }

    #[test]
    fn push_increments_count_and_size() {
        let mut buf = ObservationBuffer::new();
        buf.push(100);
        assert_eq!(buf.len(), 1);
        assert!(!buf.is_empty());

        buf.push(200);
        assert_eq!(buf.len(), 2);
    }

    #[test]
    fn clear_resets_to_empty() {
        let mut buf = ObservationBuffer::new();
        buf.push(100);
        buf.push(200);
        buf.clear();
        assert!(buf.is_empty());
        assert_eq!(buf.len(), 0);
        assert!(!buf.should_flush());
    }

    #[test]
    fn should_flush_false_below_threshold() {
        let mut buf = ObservationBuffer::new();
        for _ in 0..499 {
            buf.push(1);
        }
        assert!(!buf.should_flush());
    }

    #[test]
    fn should_flush_true_at_count_threshold() {
        let mut buf = ObservationBuffer::new();
        for _ in 0..500 {
            buf.push(1);
        }
        assert!(buf.should_flush());
    }

    #[test]
    fn should_flush_true_at_byte_threshold() {
        let mut buf = ObservationBuffer::new();
        buf.push(MAX_BUFFER_BYTES);
        assert!(buf.should_flush());
    }

    #[test]
    fn should_flush_true_when_either_threshold_exceeded() {
        let mut buf = ObservationBuffer::new();
        // Few observations but large total size
        buf.push(MAX_BUFFER_BYTES + 1);
        assert!(buf.should_flush());
    }
}
