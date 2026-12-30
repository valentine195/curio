//! Museum source connectors (NASM, SMG, V&A, AIC) with rate limiting and retry handling.

pub mod aic;
pub mod cma;
pub mod http;
pub mod nasm;
pub mod smg;
pub mod va;

use anyhow::{anyhow, Result};
use curio_core::SourceConnector;

pub fn build_connector(source_id: &str, rate_limit_rps: f64) -> Result<Box<dyn SourceConnector>> {
    match source_id {
        "nasm" => Ok(Box::new(nasm::NasmConnector::new(rate_limit_rps)?)),
        "aic" => Ok(Box::new(aic::AicConnector::new(rate_limit_rps)?)),
        "va" => Ok(Box::new(va::VaConnector::new(rate_limit_rps)?)),
        "smg" => Ok(Box::new(smg::SmgConnector::new(rate_limit_rps)?)),
        "cma" => Ok(Box::new(cma::CmaConnector::new(rate_limit_rps)?)),
        other => Err(anyhow!("Unknown source connector: '{other}'")),
    }
}
