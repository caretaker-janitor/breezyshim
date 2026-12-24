use crate::debian::apt::Apt;
use crate::tree::PyTree;
use debversion::Version;
use pyo3::prelude::*;

/// Status of a Debian package in version control compared to the archive.
#[derive(PartialEq, Eq)]
pub enum UpToDateStatus {
    /// The package in version control is up to date with the archive.
    UpToDate,
    /// The package is missing a changelog file.
    MissingChangelog,
    /// The package does not exist in the archive.
    PackageMissingInArchive {
        /// The name of the package that is missing.
        package: String,
    },
    /// The version in the tree does not exist in the archive.
    TreeVersionNotInArchive {
        /// The version found in the tree.
        tree_version: Version,
        /// The versions available in the archive.
        archive_versions: Vec<Version>,
    },
    /// There's a newer version in the archive than in the tree.
    NewArchiveVersion {
        /// The newest version in the archive.
        archive_version: Version,
        /// The version in the tree.
        tree_version: Version,
    },
}

/// Check if a Debian package in version control is up to date with the archive.
///
/// # Arguments
/// * `tree` - The tree containing the Debian package
/// * `subpath` - The path to the Debian directory in the tree
/// * `apt` - The APT interface to use for checking archive versions
///
/// # Returns
/// The status of the package compared to the archive
pub fn check_up_to_date(
    tree: &dyn PyTree,
    subpath: &std::path::Path,
    apt: &impl Apt,
) -> PyResult<UpToDateStatus> {
    use pyo3::import_exception;
    import_exception!(breezy.plugins.debian.vcs_up_to_date, MissingChangelogError);
    import_exception!(
        breezy.plugins.debian.vcs_up_to_date,
        PackageMissingInArchive
    );
    import_exception!(
        breezy.plugins.debian.vcs_up_to_date,
        TreeVersionNotInArchive
    );
    import_exception!(breezy.plugins.debian.vcs_up_to_date, NewArchiveVersion);
    Python::attach(|py| {
        let m = py.import("breezy.plugins.debian.vcs_up_to_date")?;
        let check_up_to_date = m.getattr("check_up_to_date")?;
        match check_up_to_date.call1((
            tree.to_object(py),
            subpath.to_string_lossy().to_string(),
            apt.as_pyobject(),
        )) {
            Err(e) if e.is_instance_of::<MissingChangelogError>(py) => {
                Ok(UpToDateStatus::MissingChangelog)
            }
            Err(e) if e.is_instance_of::<PackageMissingInArchive>(py) => {
                Ok(UpToDateStatus::PackageMissingInArchive {
                    package: e.into_value(py).getattr(py, "package")?.extract(py)?,
                })
            }
            Err(e) if e.is_instance_of::<TreeVersionNotInArchive>(py) => {
                let value = e.into_value(py);
                Ok(UpToDateStatus::TreeVersionNotInArchive {
                    tree_version: value.getattr(py, "tree_version")?.extract(py)?,
                    archive_versions: value
                        .getattr(py, "archive_versions")?
                        .extract::<Vec<Version>>(py)?,
                })
            }
            Err(e) if e.is_instance_of::<NewArchiveVersion>(py) => {
                let value = e.into_value(py);
                Ok(UpToDateStatus::NewArchiveVersion {
                    archive_version: value.getattr(py, "archive_version")?.extract(py)?,
                    tree_version: value.getattr(py, "tree_version")?.extract(py)?,
                })
            }
            Ok(_o) => Ok(UpToDateStatus::UpToDate),
            Err(e) => Err(e),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::debian::apt::RemoteApt;
    use crate::debian::tests::{setup, CHANGELOG};
    use crate::tree::MutableTree;
    use std::path::Path;

    #[test]
    #[serial_test::serial]
    fn test_check_up_to_date_remote_apt() {
        let Some((env, wt)) = setup() else { return };
        std::fs::create_dir(env.working_dir.join("debian")).unwrap();
        std::fs::write(env.working_dir.join("debian/changelog"), CHANGELOG).unwrap();
        wt.add(&[Path::new("debian"), Path::new("debian/changelog")])
            .unwrap();

        // A file:// repository with foo 1.0, its indexes listed in Release.
        let arch: String = Python::attach(|py| {
            let apt_pkg = py.import("apt_pkg")?;
            apt_pkg.call_method0("init")?;
            apt_pkg
                .call_method0("get_architectures")?
                .get_item(0)?
                .extract()
        })
        .unwrap();
        let repo = env.temp_dir.path().join("repo");
        let mut release = format!("Suite: sid\nComponents: main\nArchitectures: {arch}\nSHA256:\n");
        for (index, content, sha256) in [
            (
                format!("main/binary-{arch}/Packages"),
                "",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "main/source/Sources".to_string(),
                "Package: foo\nVersion: 1.0\n",
                "58d78f21ebcded90d2e20cf81eb98622b95f19e577893a2acc109df9b5e6128b",
            ),
        ] {
            let path = repo.join("dists/sid").join(&index);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, content).unwrap();
            release.push_str(&format!(" {sha256} {} {index}\n", content.len()));
        }
        std::fs::write(repo.join("dists/sid/Release"), release).unwrap();

        let apt =
            RemoteApt::from_string(&format!("file://{} sid main", repo.display()), None).unwrap();
        assert!(matches!(
            check_up_to_date(&wt, Path::new(""), &apt),
            Ok(UpToDateStatus::UpToDate)
        ));
        assert_eq!(apt.iter_source_by_name("foo").count(), 1);
    }
}
