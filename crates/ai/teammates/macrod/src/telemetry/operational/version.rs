use serde::{Serialize, Serializer};

use crate::update::ReleaseTag;

pub(super) enum BuildVersion {
    Release(ReleaseTag),
    Crate([u16; 3]),
    Development,
}

impl BuildVersion {
    pub(super) fn running() -> Self {
        Self::parse(crate::update::RELEASE_TAG, env!("CARGO_PKG_VERSION"))
    }

    pub(super) fn parse(release: Option<&str>, package: &str) -> Self {
        if let Some(tag) = release {
            return ReleaseTag::parse(tag).map_or(Self::Development, Self::Release);
        }
        if let Some(version) = crate_version(package) {
            return Self::Crate(version);
        }
        Self::Development
    }
}

fn crate_version(package: &str) -> Option<[u16; 3]> {
    let mut parts = package.split('.');
    let mut version = [0; 3];
    for part in &mut version {
        let raw = parts.next()?;
        if raw.len() > 3
            || (raw.len() > 1 && raw.starts_with('0'))
            || !raw.bytes().all(|byte| byte.is_ascii_digit())
        {
            return None;
        }
        *part = raw.parse().ok()?;
    }
    parts.next().is_none().then_some(version)
}

impl Serialize for BuildVersion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Release(tag) => tag.serialize(serializer),
            Self::Crate([major, minor, patch]) => {
                serializer.collect_str(&format_args!("{major}.{minor}.{patch}"))
            }
            Self::Development => serializer.serialize_str("dev"),
        }
    }
}
