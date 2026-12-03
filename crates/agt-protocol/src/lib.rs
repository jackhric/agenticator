pub mod board;
pub mod events;
pub mod frame;
pub mod methods;
pub mod rpc;

use ts_rs::{Config, ExportError, TS};

pub fn export_all(cfg: &Config) -> Result<(), ExportError> {
    methods::Methods::export_all(cfg)?;
    events::EventEnvelope::export_all(cfg)?;
    rpc::Request::export_all(cfg)?;
    rpc::Response::export_all(cfg)?;
    rpc::Notification::export_all(cfg)
}
