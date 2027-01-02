//! Native socket readiness and OS randomness for the single-threaded relay.
use std::{io, net::UdpSocket};

#[cfg(unix)]
mod os {
    use super::*;
    use std::os::fd::AsRawFd;

    pub type Random = std::fs::File;
    pub fn random_source() -> io::Result<Random> {
        Random::open("/dev/urandom")
    }

    pub type Socket = std::os::fd::RawFd;
    pub fn handle(socket: &UdpSocket) -> Socket {
        socket.as_raw_fd()
    }

    pub const READABLE: i16 = 1; // POLLIN
    #[cfg(target_os = "linux")]
    type Count = std::os::raw::c_ulong;
    #[cfg(not(target_os = "linux"))]
    type Count = std::os::raw::c_uint; // Darwin nfds_t

    unsafe extern "C" {
        pub fn poll(fds: *mut PollFd, count: Count, timeout: i32) -> i32;
    }

    pub fn last_error() -> io::Error {
        io::Error::last_os_error()
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::{ffi::c_void, os::windows::io::AsRawSocket, ptr};

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algorithm: *mut c_void, data: *mut u8, size: u32, flags: u32) -> i32;
    }

    pub struct Random;
    pub fn random_source() -> io::Result<Random> {
        Ok(Random)
    }
    impl io::Read for Random {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if buf.is_empty() {
                return Ok(0);
            }
            let n = buf.len().min(u32::MAX as usize) as u32;
            const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
            // SAFETY: this flag requires a null provider. The writable buffer
            // spans at least n bytes and is borrowed only during the call.
            let status = unsafe {
                BCryptGenRandom(
                    ptr::null_mut(),
                    buf.as_mut_ptr(),
                    n,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            };
            if status < 0 {
                return Err(io::Error::other(format!(
                    "BCryptGenRandom failed ({status:#x})"
                )));
            }
            Ok(n as usize)
        }
    }

    pub type Socket = usize; // Winsock SOCKET is pointer-sized.
    pub fn handle(socket: &UdpSocket) -> Socket {
        socket.as_raw_socket() as Socket
    }

    pub const READABLE: i16 = 0x0100; // POLLRDNORM
    #[link(name = "ws2_32")]
    unsafe extern "system" {
        #[link_name = "WSAPoll"]
        pub fn poll(fds: *mut PollFd, count: u32, timeout: i32) -> i32;
        fn WSAGetLastError() -> i32;
    }

    pub fn last_error() -> io::Error {
        // SAFETY: reads the last Winsock error on the calling thread.
        io::Error::from_raw_os_error(unsafe { WSAGetLastError() })
    }
}

// Packet padding and header ranges need many small reads. Buffer OS randomness
// so one syscall supplies multiple datagrams without changing its source.
pub type Random = io::BufReader<os::Random>;
pub fn random_source() -> io::Result<Random> {
    os::random_source().map(|source| io::BufReader::with_capacity(4096, source))
}

#[repr(C)]
struct PollFd {
    fd: os::Socket,
    events: i16,
    revents: i16,
}

pub fn wait(sockets: &[UdpSocket; 2]) -> io::Result<[bool; 2]> {
    let mut fds = sockets.each_ref().map(|socket| PollFd {
        fd: os::handle(socket),
        events: os::READABLE,
        revents: 0,
    });
    loop {
        // SAFETY: the two native poll records and both sockets remain valid
        // throughout this call. Neither poll nor WSAPoll retains the pointer.
        if unsafe { os::poll(fds.as_mut_ptr(), 2, -1) } >= 0 {
            return Ok(fds.map(|fd| fd.revents != 0));
        }
        let error = os::last_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}
