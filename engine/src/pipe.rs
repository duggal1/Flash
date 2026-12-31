// Blocking stdio can outlive every higher-level timeout if a helper stops draining
// stdin or writes only half a reply. The child keeps ordinary blocking stdio.
use std::io::{self, ErrorKind, IoSlice, Read, Write};
use std::os::fd::AsRawFd;
use std::time::Instant;

pub(crate) fn nonblocking(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    // SAFETY: the borrowed pipe owns fd through both calls. Only its parent end changes.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

pub(crate) struct Until<'a, T>(pub &'a mut T, pub Instant);

impl<T: AsRawFd> Until<'_, T> {
    fn transfer(
        &mut self,
        events: i16,
        mut op: impl FnMut(&mut T) -> io::Result<usize>,
    ) -> io::Result<usize> {
        let mut fd = libc::pollfd {
            fd: self.0.as_raw_fd(),
            events,
            revents: 0,
        };
        loop {
            if Instant::now() >= self.1 {
                return Err(ErrorKind::TimedOut.into());
            }
            match op(self.0) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => (),
                result => return result,
            }
            let left = self.1.saturating_duration_since(Instant::now());
            let ms = (left.as_millis() + 1).min(i32::MAX as u128) as i32;
            // SAFETY: one initialized descriptor, borrowed until poll returns.
            if unsafe { libc::poll(&mut fd, 1, ms) } < 0 {
                let e = io::Error::last_os_error();
                if e.kind() != ErrorKind::Interrupted {
                    return Err(e);
                }
            }
        }
    }
}
impl<T: Read + AsRawFd> Read for Until<'_, T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.transfer(libc::POLLIN, |p| p.read(buf))
    }
}
impl<T: Write + AsRawFd> Write for Until<'_, T> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.transfer(libc::POLLOUT, |p| p.write(buf))
    }
    fn write_vectored(&mut self, buf: &[IoSlice<'_>]) -> io::Result<usize> {
        self.transfer(libc::POLLOUT, |p| p.write_vectored(buf))
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}
