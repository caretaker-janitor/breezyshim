//! Basic support for interacting with Gitea and Forgejo
use crate::error::Error;
use crate::forge::Forge;
use pyo3::prelude::*;

/// Import a module of Breezy's Gitea plugin, which Breezy before 3.4 lacks.
fn import<'py>(py: Python<'py>, name: &str) -> Result<Bound<'py, PyModule>, Error> {
    py.import(name).map_err(|e| {
        if e.is_instance_of::<pyo3::exceptions::PyModuleNotFoundError>(py) {
            Error::NotImplemented
        } else {
            e.into()
        }
    })
}

/// Log in to the Gitea or Forgejo instance at `url` (`Error::NotImplemented` if Breezy lacks it).
pub fn login(url: &url::Url) -> Result<(), Error> {
    Python::attach(|py| {
        let m = import(py, "breezy.plugins.gitea.cmds")?;
        let cmd = m.getattr("cmd_gitea_login")?.call0()?;
        cmd.call_method0("_setup_outf")?;
        cmd.call_method1("run", (url.as_str(),))?;
        Ok(())
    })
}

/// Probe whether `url` is on a Gitea or Forgejo instance.
///
/// Returns `Error::ForgeLoginRequired` for such an instance without valid stored credentials, and
/// `Error::UnsupportedForge` for a host that answers but is not one.
pub fn probe_from_url(url: &url::Url) -> Result<Forge, Error> {
    Python::attach(|py| {
        let m = import(py, "breezy.plugins.gitea.forge")?;
        let forge = m
            .getattr("Gitea")?
            .call_method1("probe_from_url", (url.as_str(),))?;
        Ok(Forge::from(forge.unbind()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_probe_from_url() {
        let url: url::Url = "file:///srv/repo".parse().unwrap();
        let (major, minor, ..): (u32, u32, u32, String, u32) = Python::attach(|py| {
            let breezy = py.import("breezy").unwrap();
            breezy.getattr("version_info").unwrap().extract().unwrap()
        });
        match probe_from_url(&url) {
            Err(Error::UnsupportedForge(u)) => {
                assert!((major, minor) >= (3, 4));
                assert_eq!(u, url);
            }
            // Breezy before 3.4 has no Gitea plugin.
            Err(Error::NotImplemented) => {
                assert!((major, minor) < (3, 4));
                assert!(matches!(login(&url), Err(Error::NotImplemented)));
            }
            r => panic!("{:?}", r),
        }
    }
}
