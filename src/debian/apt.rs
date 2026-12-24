//! APT repository access.
use crate::error::Error;
use debian_control::apt::{Package, Source};
use debversion::Version;
use pyo3::exceptions::PyModuleNotFoundError;
use pyo3::intern;
use pyo3::prelude::*;

pyo3::import_exception!(breezy.plugins.debian.apt_repo, NoAptSources);

lazy_static::lazy_static! {
    static ref apt_mutex: std::sync::Mutex<()> = std::sync::Mutex::new(());
}

/// Run `f` with `apt` entered, as a Python `with apt:` block would.
///
/// breezy-debian functions such as `check_up_to_date` enter the apt object
/// they are given, and a `RemoteApt` can not be entered twice, so it is only
/// entered for one call at a time.
fn with_entered<'py, R>(
    apt: &Bound<'py, PyAny>,
    f: impl FnOnce(&Bound<'py, PyAny>) -> PyResult<R>,
) -> PyResult<R> {
    let py = apt.py();
    apt.call_method0(intern!(py, "__enter__"))?;
    let result = f(apt);
    let exc_info = match &result {
        Ok(_) => (py.None(), py.None(), py.None()),
        Err(e) => (
            e.get_type(py).into_any().unbind(),
            e.value(py).clone().into_any().unbind(),
            e.traceback(py)
                .map_or(py.None(), |tb| tb.into_any().unbind()),
        ),
    };
    apt.call_method1(intern!(py, "__exit__"), exc_info)?;
    result
}

/// Collect what a Python iterator yields, stopping at `NoAptSources`.
fn collect<T>(iter: Bound<'_, PyAny>) -> PyResult<Vec<T>>
where
    T: for<'a, 'py> FromPyObject<'a, 'py>,
{
    let mut items = Vec::new();
    for item in iter.try_iter()? {
        match item {
            Ok(item) => items.push(item.extract().map_err(Into::into)?),
            Err(e) if e.is_instance_of::<NoAptSources>(iter.py()) => break,
            Err(e) => return Err(e),
        }
    }
    Ok(items)
}

/// Interface for interacting with APT repositories.
///
/// This trait defines methods for retrieving packages and other information
/// from APT repositories, both local and remote.
pub trait Apt {
    /// Get the underlying Py<PyAny>
    fn as_pyobject(&self) -> &Py<PyAny>;
    // Retrieve the orig tarball from the repository.
    //
    // # Arguments
    // * `source_name` - The name of the source package to retrieve.
    // * `target_directory` - The directory to store the orig tarball in.
    // * `orig_version` - The version of the orig tarball to retrieve.
    //
    // # Returns
    // * `Ok(())` - If the orig tarball was successfully retrieved.
    /// Retrieve the orig tarball from the repository.
    ///
    /// # Arguments
    /// * `source_name` - The name of the source package to retrieve
    /// * `target_directory` - The directory to store the orig tarball in
    /// * `orig_version` - The version of the orig tarball to retrieve
    ///
    /// # Returns
    /// * `Ok(())` - If the orig tarball was successfully retrieved
    fn retrieve_orig(
        &self,
        source_name: &str,
        target_directory: &std::path::Path,
        orig_version: Option<&Version>,
    ) -> Result<(), Error> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            with_entered(self.as_pyobject().bind(py), |apt| {
                apt.call_method1(
                    "retrieve_orig",
                    (
                        source_name,
                        target_directory.to_string_lossy().to_string(),
                        orig_version.map(|v| v.to_string()),
                    ),
                )?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Retrieve the source package from the repository.
    ///
    /// # Arguments
    /// * `source_name` - The name of the source package to retrieve.
    /// * `target_directory` - The directory to store the source package in.
    /// * `source_version` - The version of the source package to retrieve.
    ///
    /// # Returns
    /// * `Ok(())` - If the source package was successfully retrieved.
    fn retrieve_source(
        &self,
        source_name: &str,
        target_directory: &std::path::Path,
        source_version: Option<&Version>,
    ) -> Result<(), Error> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            with_entered(self.as_pyobject().bind(py), |apt| {
                apt.call_method1(
                    "retrieve_source",
                    (
                        source_name,
                        target_directory.to_string_lossy().to_string(),
                        source_version.map(|v| v.to_string()),
                    ),
                )?;
                Ok(())
            })?;
            Ok(())
        })
    }

    /// Retrieve the binary package from the repository.
    fn iter_sources(&self) -> Box<dyn Iterator<Item = Source>> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            let items = with_entered(self.as_pyobject().bind(py), |apt| {
                collect(apt.call_method0("iter_sources")?)
            });
            Box::new(items.unwrap().into_iter())
        })
    }

    /// Retrieve the binary package from the repository.
    fn iter_binaries(&self) -> Box<dyn Iterator<Item = Package>> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            let items = with_entered(self.as_pyobject().bind(py), |apt| {
                collect(apt.call_method0("iter_binaries")?)
            });
            Box::new(items.unwrap().into_iter())
        })
    }

    /// Retrieve source package by name.
    fn iter_source_by_name(&self, name: &str) -> Box<dyn Iterator<Item = Source>> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            let items = with_entered(self.as_pyobject().bind(py), |apt| {
                collect(apt.call_method1("iter_source_by_name", (name,))?)
            });
            Box::new(items.unwrap().into_iter())
        })
    }

    /// Retrieve binary package by name.
    fn iter_binary_by_name(&self, name: &str) -> Box<dyn Iterator<Item = Package>> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            let items = with_entered(self.as_pyobject().bind(py), |apt| {
                collect(apt.call_method1("iter_binary_by_name", (name,))?)
            });
            Box::new(items.unwrap().into_iter())
        })
    }
}

/// Interface to a local APT repository.
///
/// This struct provides access to the APT repositories configured on the local system.
pub struct LocalApt(Py<PyAny>);

impl Apt for LocalApt {
    fn as_pyobject(&self) -> &Py<PyAny> {
        &self.0
    }
}

impl<'py> IntoPyObject<'py> for LocalApt {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.0.clone_ref(py).into_bound(py))
    }
}

impl LocalApt {
    /// Create a new LocalApt instance.
    ///
    /// # Arguments
    /// * `rootdir` - Optional root directory for the APT configuration
    ///
    /// # Returns
    /// A new LocalApt instance or an error
    pub fn new(rootdir: Option<&std::path::Path>) -> Result<Self, Error> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            let m = match PyModule::import(py, "breezy.plugins.debian.apt_repo") {
                Ok(m) => m,
                Err(e) if e.is_instance_of::<PyModuleNotFoundError>(py) => {
                    return Err(Error::DependencyNotPresent(
                        "breezy.plugins.debian".to_string(),
                        "Install the brz-debian plugin".to_string(),
                    ));
                }
                Err(e) => return Err(e.into()),
            };
            let apt = m.getattr("LocalApt")?;
            let apt = apt.call1((rootdir.map(|p| p.to_string_lossy().to_string()),))?;
            Ok(Self(apt.into()))
        })
    }
}

impl Default for LocalApt {
    fn default() -> Self {
        LocalApt::new(None).expect("Failed to create LocalApt instance")
    }
}

/// Interface to a remote APT repository.
///
/// This struct provides access to APT repositories on remote servers.
pub struct RemoteApt(Py<PyAny>);

impl<'py> IntoPyObject<'py> for RemoteApt {
    type Target = PyAny;
    type Output = Bound<'py, PyAny>;
    type Error = PyErr;

    fn into_pyobject(self, py: Python<'py>) -> Result<Self::Output, Self::Error> {
        Ok(self.0.clone_ref(py).into_bound(py))
    }
}

impl RemoteApt {
    /// Create a new RemoteApt instance.
    ///
    /// # Arguments
    /// * `mirror_uri` - URI of the APT mirror
    /// * `distribution` - Optional distribution name (e.g., "unstable")
    /// * `components` - Optional list of components (e.g., "main", "contrib")
    /// * `key_path` - Optional path to the GPG key file
    ///
    /// # Returns
    /// A new RemoteApt instance or an error
    pub fn new(
        mirror_uri: &url::Url,
        distribution: Option<&str>,
        components: Option<Vec<String>>,
        key_path: Option<&std::path::Path>,
    ) -> Result<Self, Error> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            let m = match PyModule::import(py, "breezy.plugins.debian.apt_repo") {
                Ok(m) => m,
                Err(e) if e.is_instance_of::<PyModuleNotFoundError>(py) => {
                    return Err(Error::DependencyNotPresent(
                        "breezy.plugins.debian".to_string(),
                        "Install the brz-debian plugin".to_string(),
                    ));
                }
                Err(e) => return Err(e.into()),
            };
            let apt = m.getattr("RemoteApt")?;
            let apt = apt.call1((
                mirror_uri.as_str(),
                distribution,
                components,
                key_path.map(|p| p.to_string_lossy().to_string()),
            ))?;
            Ok(Self(apt.into()))
        })
    }

    /// Create a new RemoteApt instance from an APT sources.list entry string.
    ///
    /// # Arguments
    /// * `text` - Text from a sources.list entry
    /// * `key_path` - Optional path to the GPG key file
    ///
    /// # Returns
    /// A new RemoteApt instance or an error
    pub fn from_string(text: &str, key_path: Option<&std::path::Path>) -> Result<Self, Error> {
        let _mutex = apt_mutex.lock().unwrap();
        Python::attach(|py| {
            let m = match PyModule::import(py, "breezy.plugins.debian.apt_repo") {
                Ok(m) => m,
                Err(e) if e.is_instance_of::<PyModuleNotFoundError>(py) => {
                    return Err(Error::DependencyNotPresent(
                        "breezy.plugins.debian".to_string(),
                        "Install the brz-debian plugin".to_string(),
                    ));
                }
                Err(e) => return Err(e.into()),
            };
            let apt = m.getattr("RemoteApt")?;
            let apt = apt.call_method1(
                "from_string",
                (text, key_path.map(|p| p.to_string_lossy().to_string())),
            )?;
            Ok(Self(apt.into()))
        })
    }
}

impl Apt for RemoteApt {
    fn as_pyobject(&self) -> &Py<PyAny> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_local_apt_retrieve_orig() {
        let apt = match LocalApt::new(None) {
            Ok(apt) => apt,
            Err(Error::DependencyNotPresent(dep, _)) if dep == "breezy.plugins.debian" => {
                // Skip test if brz-debian plugin is not installed
                return;
            }
            Err(e) => panic!("Unexpected error creating LocalApt: {:?}", e),
        };
        let td = tempfile::tempdir().unwrap();

        match apt.retrieve_orig("apt", td.path(), None) {
            Ok(_) => {
                // Verify the orig file is there
                let entries = td.path().read_dir().unwrap().collect::<Vec<_>>();
                assert_eq!(entries.len(), 1);
                let entry = entries[0].as_ref().unwrap();
                assert!(entry.file_name().to_str().unwrap().starts_with("apt_"),);
                assert!(entry
                    .file_name()
                    .to_str()
                    .unwrap()
                    .ends_with(".orig.tar.gz"),);
            }
            Err(Error::NotImplemented) => {
                // This is expected, LocalApt does not implement this method
            }
            Err(e) => panic!("Unexpected error: {:?}", e),
        }
    }

    #[test]
    #[ignore] // Sometimes hangs
    fn test_local_apt() {
        let apt = match LocalApt::new(None) {
            Ok(apt) => apt,
            Err(Error::DependencyNotPresent(dep, _)) if dep == "breezy.plugins.debian" => {
                // Skip test if brz-debian plugin is not installed
                return;
            }
            Err(e) => panic!("Unexpected error creating LocalApt: {:?}", e),
        };
        let package = apt.iter_binaries().next().unwrap();
        assert!(package.name().is_some());
        assert!(package.version().is_some());
        let mut sources = apt.iter_sources();
        if let Some(source) = sources.next() {
            assert!(source.package().is_some());
            let source = apt.iter_source_by_name("dpkg").next().unwrap();
            assert_eq!(source.package().unwrap(), "dpkg");
            let package = apt.iter_binary_by_name("dpkg").next().unwrap();
            assert_eq!(package.name().unwrap(), "dpkg");
        }
    }
}
