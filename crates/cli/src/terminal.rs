//! Typing a secret without showing it. The line is read from the terminal itself (CONIN$, /dev/tty), with
//! echo off, into buffers that are overwritten afterwards. Standard input stays free for other data.
use std::io;
use zeroize::Zeroizing;

/// The longest line accepted. A 24-word phrase has fewer than 220 characters.
const LIMIT: usize = 1024;

/// Shows `prompt` on the terminal and reads one line without echo. Fails if there is no terminal.
pub fn read_hidden(prompt: &str) -> io::Result<Zeroizing<String>> {
    imp::read_hidden(prompt)
}

fn too_long() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "the line is too long")
}

#[cfg(windows)]
mod imp {
    use super::{too_long, LIMIT};
    use crate::files::imp::wide;
    use std::{
        ffi::OsStr,
        io,
        ptr::{null, null_mut},
        sync::atomic::{AtomicPtr, AtomicU32, Ordering},
    };
    use windows_sys::{
        core::BOOL,
        Win32::{
            Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE},
            Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
            System::Console::{
                GetConsoleMode, ReadConsoleW, SetConsoleCtrlHandler, SetConsoleMode, WriteConsoleW, ENABLE_ECHO_INPUT,
                ENABLE_LINE_INPUT, ENABLE_PROCESSED_INPUT,
            },
        },
    };
    use zeroize::{Zeroize, Zeroizing};

    struct Console(HANDLE);
    impl Console {
        fn open(name: &str) -> io::Result<Self> {
            let handle = unsafe {
                CreateFileW(
                    wide(OsStr::new(name)).as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                )
            };
            if handle == INVALID_HANDLE_VALUE {
                return Err(io::Error::new(io::ErrorKind::NotFound, "there is no console to type into"));
            }
            Ok(Self(handle))
        }

        fn write(&self, text: &str) -> io::Result<()> {
            let units: Vec<u16> = text.encode_utf16().collect();
            let mut written = 0;
            if unsafe { WriteConsoleW(self.0, units.as_ptr(), units.len() as u32, &mut written, null()) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }
    impl Drop for Console {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    // What Ctrl+C must put back before the process ends: the console outlives this program.
    static INPUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());
    static MODE: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn restore_on_ctrl_c(_event: u32) -> BOOL {
        let input = INPUT.load(Ordering::SeqCst);
        if !input.is_null() {
            unsafe { SetConsoleMode(input, MODE.load(Ordering::SeqCst)) };
        }
        0 // and let the default handler end the process
    }

    /// Echo is off while this lives.
    struct EchoOff<'a>(&'a Console);
    impl<'a> EchoOff<'a> {
        fn new(input: &'a Console) -> io::Result<Self> {
            let mut mode = 0;
            if unsafe { GetConsoleMode(input.0, &mut mode) } == 0 {
                return Err(io::Error::new(io::ErrorKind::NotFound, "the input is not a console"));
            }
            MODE.store(mode, Ordering::SeqCst);
            INPUT.store(input.0, Ordering::SeqCst);
            unsafe { SetConsoleCtrlHandler(Some(restore_on_ctrl_c), 1) };
            let hidden = (mode | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT) & !ENABLE_ECHO_INPUT;
            if unsafe { SetConsoleMode(input.0, hidden) } == 0 {
                let error = io::Error::last_os_error();
                drop(Self(input));
                return Err(error);
            }
            Ok(Self(input))
        }
    }
    impl Drop for EchoOff<'_> {
        fn drop(&mut self) {
            unsafe {
                SetConsoleMode(self.0 .0, MODE.load(Ordering::SeqCst));
                SetConsoleCtrlHandler(Some(restore_on_ctrl_c), 0);
            }
            INPUT.store(null_mut(), Ordering::SeqCst);
        }
    }

    pub fn read_hidden(prompt: &str) -> io::Result<Zeroizing<String>> {
        let input = Console::open("CONIN$")?;
        let output = Console::open("CONOUT$")?;
        output.write(prompt)?;
        let mut line = Zeroizing::new(Vec::<u16>::with_capacity(LIMIT));
        let mut chunk = Zeroizing::new([0u16; LIMIT]);
        let mut overflow = false;
        {
            let _echo = EchoOff::new(&input)?;
            loop {
                let mut read = 0u32;
                let ok = unsafe { ReadConsoleW(input.0, chunk.as_mut_ptr().cast(), LIMIT as u32, &mut read, null()) };
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                let got = &chunk[..read as usize];
                let end = got.iter().position(|&unit| unit == u16::from(b'\n'));
                let take = &got[..end.unwrap_or(got.len())];
                if line.len() + take.len() > LIMIT {
                    overflow = true;
                } else if !overflow {
                    line.extend_from_slice(take);
                }
                if end.is_some() || read == 0 {
                    break;
                }
            }
        }
        output.write("\r\n")?; // the Enter that was not echoed
        if overflow {
            return Err(too_long());
        }
        while line.last() == Some(&u16::from(b'\r')) {
            line.pop();
        }
        match String::from_utf16(&line) {
            Ok(text) => Ok(Zeroizing::new(text)),
            Err(_) => {
                line.zeroize();
                Err(io::Error::new(io::ErrorKind::InvalidData, "the text is not valid Unicode"))
            }
        }
    }
}

#[cfg(unix)]
mod imp {
    use super::{too_long, LIMIT};
    use std::{
        io::{self, Read, Write},
        os::fd::AsRawFd,
    };
    use zeroize::{Zeroize, Zeroizing};

    /// Echo is off while this lives.
    struct EchoOff {
        fd: i32,
        saved: libc::termios,
    }
    impl EchoOff {
        fn new(fd: i32) -> io::Result<Self> {
            let mut term = unsafe { std::mem::zeroed::<libc::termios>() };
            if unsafe { libc::tcgetattr(fd, &mut term) } != 0 {
                return Err(io::Error::last_os_error());
            }
            let saved = term;
            term.c_lflag &= !libc::ECHO;
            term.c_lflag |= libc::ICANON;
            if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &term) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self { fd, saved })
        }
    }
    impl Drop for EchoOff {
        fn drop(&mut self) {
            unsafe { libc::tcsetattr(self.fd, libc::TCSANOW, &self.saved) };
        }
    }

    pub fn read_hidden(prompt: &str) -> io::Result<Zeroizing<String>> {
        let mut tty = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty")?;
        tty.write_all(prompt.as_bytes())?;
        tty.flush()?;
        let mut line = Zeroizing::new(Vec::<u8>::with_capacity(LIMIT));
        let mut chunk = Zeroizing::new([0u8; LIMIT]);
        let mut overflow = false;
        {
            let _echo = EchoOff::new(tty.as_raw_fd())?;
            loop {
                let read = tty.read(&mut chunk[..])?;
                let got = &chunk[..read];
                let end = got.iter().position(|&byte| byte == b'\n');
                let take = &got[..end.unwrap_or(got.len())];
                if line.len() + take.len() > LIMIT {
                    overflow = true;
                } else if !overflow {
                    line.extend_from_slice(take);
                }
                if end.is_some() || read == 0 {
                    break;
                }
            }
        }
        tty.write_all(b"\n")?; // the Enter that was not echoed
        if overflow {
            return Err(too_long());
        }
        match String::from_utf8(std::mem::take(&mut *line)) {
            Ok(text) => Ok(Zeroizing::new(text)),
            Err(error) => {
                error.into_bytes().zeroize();
                Err(io::Error::new(io::ErrorKind::InvalidData, "the text is not UTF-8"))
            }
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod imp {
    pub fn read_hidden(_prompt: &str) -> std::io::Result<zeroize::Zeroizing<String>> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no terminal on this system"))
    }
}
