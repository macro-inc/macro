//! A sandbox's egress sockets.
//!
//! Each sandbox has a directory of its own under the service's state
//! directory, holding the Unix sockets its relays reach (`sdk.sock`, and for
//! a module run `module.sock` and `npm.sock`), served by the Deno runtime
//! (`code_execution_outbound`). Only that directory is mounted
//! into the sandbox. The parent directory is `0711`, so a process that got
//! out of its sandbox can't list the others.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use tokio::net::UnixListener;

/// The sockets of one sandbox, removed with [`SocketDir::remove`].
#[derive(Debug)]
pub struct SocketDir {
    path: PathBuf,
}

impl SocketDir {
    /// Make `parent/<id>`, readable and traversable by the sandbox's uid.
    pub fn create(parent: &Path, id: uuid::Uuid) -> std::io::Result<Self> {
        let path = parent.join(id.to_string());
        std::fs::create_dir(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
        Ok(Self { path })
    }

    /// The directory, bound at [`crate::bwrap::EGRESS_DIR`] in the sandbox.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Listen on `name` in it, connectable by the sandbox's uid.
    pub fn listen(&self, name: &str) -> std::io::Result<UnixListener> {
        let socket = self.path.join(name);
        let listener = UnixListener::bind(&socket)?;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o666))?;
        Ok(listener)
    }

    /// Remove the directory and its sockets.
    pub fn remove(self) -> std::io::Result<()> {
        std::fs::remove_dir_all(&self.path)
    }
}

/// Make the parent of every sandbox's socket directory, `0711`.
pub fn prepare_parent(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o711))
}
