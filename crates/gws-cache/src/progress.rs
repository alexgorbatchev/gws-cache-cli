use tokio::sync::mpsc::UnboundedSender;

/// A destination for human-readable status lines. The default discards them.
#[derive(Clone, Debug, Default)]
pub struct Progress(Option<UnboundedSender<String>>);

impl Progress {
    pub fn new(sender: UnboundedSender<String>) -> Self {
        Self(Some(sender))
    }
    /// A receiver that went away never affects the synchronization.
    pub(crate) fn send(&self, line: String) {
        if let Some(sender) = &self.0 {
            let _ = sender.send(line);
        }
    }
}
