/// The one source of new identifiers. Injected so tests are deterministic.
pub trait IdGen: Send + Sync {
    /// A new unique id. It must be a UUID, because providers use session ids
    /// as their own.
    fn next_id(&self) -> String;
}
