use agt_core::ids::IdGen;

#[derive(Debug, Clone, Copy, Default)]
pub struct UuidIds;

impl IdGen for UuidIds {
    #[expect(
        clippy::disallowed_methods,
        reason = "this is the IdGen the ban points everyone to"
    )]
    fn next_id(&self) -> String {
        uuid::Uuid::new_v4().to_string()
    }
}
