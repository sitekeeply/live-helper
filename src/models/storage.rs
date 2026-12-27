//! Dedicated, owner-only file. Its type is never a web response. Public data is
//! projected explicitly by Models::view. Voice settings and exports do not read it.
use super::{catalog::Params, decision::Session};
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved {
    pub selected: Option<String>,
    pub connections: BTreeMap<String, Profile>,
    #[serde(skip)]
    pub blocked: bool,
}
impl Saved {
    pub fn blocked() -> Self {
        Self {
            blocked: true,
            ..Default::default()
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    pub key: Option<String>,
    pub model: String,
    pub params: BTreeMap<String, Params>,
    pub sessions: BTreeMap<String, Session>,
}

const FILE: &str = "connections.json";
fn directory(data: &Path, create: bool) -> Result<PathBuf> {
    let dir = data.join("model-access");
    if dir.symlink_metadata().is_err() && create {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&dir)?;
        }
        #[cfg(not(unix))]
        fs::create_dir(&dir)?;
    }
    match dir.symlink_metadata() {
        Ok(meta) => {
            ensure!(meta.is_dir(), "not a private directory");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                ensure!(meta.permissions().mode() & 0o077 == 0, "insecure directory");
            }
        }
        Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => return Ok(dir),
        Err(e) => return Err(e.into()),
    }
    match dir.join(FILE).symlink_metadata() {
        Ok(meta) => {
            ensure!(
                meta.is_file() && meta.len() <= 1024 * 1024,
                "invalid private store"
            );
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                ensure!(
                    meta.mode() & 0o077 == 0 && meta.nlink() == 1,
                    "insecure file"
                );
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(dir)
}
pub(super) fn load(data: &Path) -> Result<Saved> {
    let path = directory(data, false)?.join(FILE);
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Saved::default()),
        Err(e) => Err(e.into()),
    }
}
pub(super) fn save(data: &Path, s: &Saved) -> Result<()> {
    ensure!(!s.blocked);
    let root = directory(data, true)?;
    crate::data::save(&root, FILE, s)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_profile_is_not_in_status_or_voice_settings() {
        let tmp = tempfile::tempdir().unwrap();
        let token = uuid::Uuid::new_v4().to_string();
        let mut saved = Saved::default();
        saved.connections.insert(
            "openai".into(),
            Profile {
                key: Some(token.clone()),
                model: "gpt-4.1-mini".into(),
                ..Default::default()
            },
        );
        save(tmp.path(), &saved).unwrap();
        let models = super::super::Models::open(tmp.path());
        let s = models.inner.lock().unwrap();
        assert!(s.saved.connections["openai"].key.as_deref() == Some(&token));
        let view = models.view(&s);
        assert!(!view.to_string().contains(&token));
        assert!(!tmp.path().join("settings.json").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let dir = directory(tmp.path(), false).unwrap();
            assert_eq!(dir.metadata().unwrap().mode() & 0o777, 0o700);
            assert_eq!(dir.join(FILE).metadata().unwrap().mode() & 0o777, 0o600);
        }
    }
    #[cfg(unix)]
    #[test]
    fn no_symlinks_or_silent_repair_of_broken_configuration() {
        use std::os::unix::fs::symlink;
        let tmp = tempfile::tempdir().unwrap();
        let target = tempfile::tempdir().unwrap();
        symlink(target.path(), tmp.path().join("model-access")).unwrap();
        assert!(save(tmp.path(), &Saved::default()).is_err());
        assert!(!target.path().join(FILE).exists());
        let dir = directory(target.path(), true).unwrap();
        fs::write(dir.join(FILE), b"{").unwrap();
        let models = super::super::Models::open(target.path());
        let s = models.inner.lock().unwrap();
        assert!(s.saved.blocked);
        assert!(save(target.path(), &s.saved).is_err());
        assert_eq!(fs::read(dir.join(FILE)).unwrap(), b"{");
    }
}
