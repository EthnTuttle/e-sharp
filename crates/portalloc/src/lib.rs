//! A library for cooperative port allocation between multiple processes.
//!
//! This prevents port conflicts when running multiple dev environments or tests
//! in parallel by tracking allocated ports in a shared file.

mod data;
mod util;

use std::path::PathBuf;

use anyhow::bail;

use crate::data::DataDir;

/// Environment variable to override the data directory.
pub const PORTALLOC_DATA_DIR_ENV: &str = "EHASH_PORTALLOC_DATA_DIR";

/// Allocates a range of `range_size` consecutive ports.
///
/// Returns the first port in the allocated range.
///
/// # Example
///
/// ```ignore
/// let base_port = portalloc::port_alloc(3)?;
/// // Now you can use ports base_port, base_port+1, base_port+2
/// ```
pub fn port_alloc(range_size: u16) -> anyhow::Result<u16> {
    if range_size == 0 {
        bail!("Can't allocate range of 0 ports");
    }

    let mut data_dir = DataDir::new(data_dir()?)?;

    data_dir.with_lock(|data_dir| {
        let mut data = data_dir.load_data()?;
        let base_port = data.get_free_port_range(range_size);
        data_dir.store_data(&data)?;
        Ok(base_port)
    })
}

fn data_dir() -> anyhow::Result<PathBuf> {
    if let Some(env) = std::env::var_os(PORTALLOC_DATA_DIR_ENV) {
        Ok(PathBuf::from(env))
    } else if let Some(dir) = dirs::cache_dir() {
        Ok(dir.join("ehash-portalloc"))
    } else {
        bail!(
            "Could not determine port alloc data dir. Try setting {}",
            PORTALLOC_DATA_DIR_ENV
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_port_alloc() {
        let port1 = port_alloc(1).unwrap();
        let port2 = port_alloc(1).unwrap();
        assert_ne!(port1, port2);
        assert!(port1 >= 10000 && port1 <= 32000);
        assert!(port2 >= 10000 && port2 <= 32000);
    }

    #[test]
    fn test_port_alloc_range() {
        let base = port_alloc(5).unwrap();
        assert!(base >= 10000 && base <= 32000 - 5);
    }
}
