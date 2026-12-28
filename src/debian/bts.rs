//! The Debian bug tracker as a forge.
use crate::error::Error;
use crate::forge::Forge;
use pyo3::prelude::*;

/// Get the Debian bug tracker forge, which files a merge proposal as a bug
/// with the changes attached as a patch.
pub fn get_forge() -> Result<Forge, Error> {
    Python::attach(|py| {
        let m = py.import("breezy.plugins.debian.bts")?;
        Ok(Forge::from(m.call_method0("DebianBtsForge")?.unbind()))
    })
}

#[cfg(test)]
mod tests {
    #[test]
    #[serial_test::serial]
    fn test_get_forge() {
        let Some((_env, _wt)) = crate::debian::tests::setup() else {
            return;
        };
        let forge = super::get_forge().unwrap();
        assert_eq!(forge.base_url().as_str(), "https://bugs.debian.org/");
        assert_eq!(forge.forge_kind(), "DebianBtsForge");
    }
}
