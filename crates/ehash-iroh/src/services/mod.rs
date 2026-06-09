//! Service trait definitions for ehash daemons.

pub mod jdc;
pub mod mint;
pub mod translator;

pub use jdc::EhashJdcService;
pub use mint::EhashMintService;
pub use translator::EhashTranslatorService;
