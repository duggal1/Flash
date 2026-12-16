//! Optional dormant launch. No WebKit, microphone, screen access or planner.
//! Only another instance of this executable may wake it. No user commands
//! or audio ever cross the rendezvous socket.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::fd::AsRawFd,
    os::unix::{
        fs::{FileTypeExt, OpenOptionsExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    time::Duration,
};
extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
    fn getsockopt(fd: i32, level: i32, opt: i32, ptr: *mut i32, size: *mut u32) -> i32;
    fn proc_pidpath(pid: i32, buf: *mut u8, size: u32) -> i32;
    fn getpeereid(fd: i32, user: *mut u32, group: *mut u32) -> i32;
    fn geteuid() -> u32;
}

pub fn root() -> io::Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?)
            .join("Library/Application Support/studio.flash.desktop/Models-v1"),
    )
}
fn same_binary(socket: &UnixStream) -> bool {
    let fd = socket.as_raw_fd();
    let (mut uid, mut gid, mut pid, mut len) = (0, 0, 0, 4);
    let mut path = [0u8; 4096];
    // Darwin SOL_LOCAL, LOCAL_PEERPID. Verify the kernel's peer identity
    // on both sides before interpreting even the one-byte activation.
    let n = unsafe {
        if getpeereid(fd, &mut uid, &mut gid) != 0
            || uid != geteuid()
            || getsockopt(fd, 0, 2, &mut pid, &mut len) != 0
            || len != 4
            || pid <= 0
        {
            return false;
        }
        proc_pidpath(pid, path.as_mut_ptr(), path.len() as u32)
    };
    n > 0
        && std::env::current_exe()
            .is_ok_and(|me| me.as_os_str().as_encoded_bytes() == &path[..n as usize])
}
fn channel(root: &Path) -> PathBuf {
    root.join(".wake")
}
pub fn acquire(root: &Path) -> io::Result<File> {
    fs::create_dir_all(root)?;
    let lock = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .mode(0o600)
        .open(root.join(".owner"))?;
    if unsafe { flock(lock.as_raw_fd(), 2 | 4) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(lock)
}
fn timeout(stream: &UnixStream) -> io::Result<()> {
    let d = Some(Duration::from_millis(500));
    stream.set_read_timeout(d)?;
    stream.set_write_timeout(d)
}
pub fn wake(root: &Path, probe: bool) -> io::Result<()> {
    let mut stream = UnixStream::connect(channel(root))?;
    timeout(&stream)?;
    if !same_binary(&stream) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    stream.write_all(if probe { b"?" } else { b"+" })?;
    let mut reply = [0u8];
    stream.read_exact(&mut reply)?;
    if reply != *b"!" {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}
pub struct Standby(UnixListener, PathBuf);
impl Standby {
    pub fn bind(root: &Path) -> io::Result<Self> {
        let path = channel(root);
        if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_socket()) {
            fs::remove_file(&path)?;
        }
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        Ok(Self(listener, path))
    }
    pub fn wait(&self) -> io::Result<()> {
        loop {
            let (mut socket, _) = self.0.accept()?;
            if !same_binary(&socket) {
                continue;
            }
            timeout(&socket)?;
            let mut signal = [0u8];
            if socket.read_exact(&mut signal).is_err() {
                continue;
            }
            match signal[0] {
                b'?' => {
                    socket.write_all(b"!")?;
                }
                b'+' => {
                    socket.write_all(b"!")?;
                    return Ok(());
                }
                _ => {}
            }
        }
    }
}
impl Drop for Standby {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.1);
    }
}
