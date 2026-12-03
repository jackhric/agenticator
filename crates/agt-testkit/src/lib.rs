#![expect(
    clippy::expect_used,
    reason = "test support: a failed expectation should fail the calling test"
)]

pub mod contract;
pub mod process;
pub mod provider;
