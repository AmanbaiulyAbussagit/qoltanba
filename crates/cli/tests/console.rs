//! A phrase typed at a terminal does not show. The program runs inside a pseudo console (ConPTY), the test types
//! into it like a keyboard and reads everything the screen would show.
#![cfg(windows)]

use std::{
    fs::File,
    io::{Read, Write},
    os::windows::io::FromRawHandle,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    System::{
        Console::{ClosePseudoConsole, CreatePseudoConsole, COORD, HPCON},
        Pipes::CreatePipe,
        Threading::{
            CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess, InitializeProcThreadAttributeList,
            UpdateProcThreadAttribute, WaitForSingleObject, EXTENDED_STARTUPINFO_PRESENT, PROCESS_INFORMATION,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, STARTF_USESTDHANDLES, STARTUPINFOEXW,
        },
    },
};

// Published BIP-39 conformance input, derived only during tests.
fn fixture() -> &'static str {
    static VALUE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        bip0039::Mnemonic::<bip0039::English>::from_entropy(&[0; 32]).unwrap().phrase().to_owned()
    });
    VALUE.as_str()
}
const ADDRESS: &str = "utest1sncndplmjvr6mfwtlevyugt95ywzr46f8yesvyvjgzyq5zj2nel3u8whfcuccz37wz4jjkn5pgszsn74fjc9s2gk\
                       rqfjw6l6hsh42cfg";

/// Runs `command` in a new pseudo console, types `typed` after `prompt` appears, and returns the exit code
/// and all that the console showed.
fn in_console(command: &str, prompt: &str, typed: &str) -> (u32, String) {
    unsafe {
        let (mut input_read, mut input_write, mut output_read, mut output_write): (HANDLE, HANDLE, HANDLE, HANDLE) =
            (null_mut(), null_mut(), null_mut(), null_mut());
        assert_ne!(CreatePipe(&mut input_read, &mut input_write, null(), 0), 0);
        assert_ne!(CreatePipe(&mut output_read, &mut output_write, null(), 0), 0);
        let mut console: HPCON = 0;
        assert_eq!(CreatePseudoConsole(COORD { X: 200, Y: 50 }, input_read, output_write, 0, &mut console), 0);
        CloseHandle(input_read);
        CloseHandle(output_write);

        // The console must be read all the time, or the program blocks when it writes.
        let screen = Arc::new(Mutex::new(Vec::new()));
        let reader = {
            let screen = screen.clone();
            let mut output = File::from_raw_handle(output_read);
            std::thread::spawn(move || {
                let mut chunk = [0u8; 4096];
                while let Ok(read @ 1..) = output.read(&mut chunk) {
                    screen.lock().unwrap().extend_from_slice(&chunk[..read]);
                }
            })
        };

        let mut size = 0;
        InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut size);
        let mut attributes = vec![0u64; size.div_ceil(8)];
        let list = attributes.as_mut_ptr().cast();
        assert_ne!(InitializeProcThreadAttributeList(list, 1, 0, &mut size), 0);
        assert_ne!(
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                console as *const core::ffi::c_void,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            ),
            0
        );
        let mut startup: STARTUPINFOEXW = std::mem::zeroed();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.lpAttributeList = list;
        // Without this the child takes the redirected standard handles of the test runner instead of the console.
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        let mut line: Vec<u16> = command.encode_utf16().chain([0]).collect();
        let mut process: PROCESS_INFORMATION = std::mem::zeroed();
        assert_ne!(
            CreateProcessW(
                null(),
                line.as_mut_ptr(),
                null(),
                null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT,
                null(),
                null(),
                &startup.StartupInfo,
                &mut process,
            ),
            0,
            "{}",
            std::io::Error::last_os_error()
        );

        let shown = |screen: &Arc<Mutex<Vec<u8>>>| String::from_utf8_lossy(&screen.lock().unwrap()).into_owned();
        let start = Instant::now();
        while !shown(&screen).contains(prompt) {
            assert!(start.elapsed() < Duration::from_secs(60), "no prompt; the screen: {:?}", shown(&screen));
            std::thread::sleep(Duration::from_millis(50));
        }
        let mut keyboard = File::from_raw_handle(input_write);
        keyboard.write_all(typed.as_bytes()).unwrap();
        keyboard.write_all(b"\r").unwrap();
        keyboard.flush().unwrap();

        assert_eq!(WaitForSingleObject(process.hProcess, 120_000), WAIT_OBJECT_0, "the program did not finish");
        let mut code = 0;
        GetExitCodeProcess(process.hProcess, &mut code);
        CloseHandle(process.hProcess);
        CloseHandle(process.hThread);
        DeleteProcThreadAttributeList(list);
        // Closing the console delivers what is left of the screen and ends the reader.
        ClosePseudoConsole(console);
        drop(keyboard);
        reader.join().unwrap();
        (code, shown(&screen))
    }
}

#[test]
fn a_phrase_typed_at_the_terminal_does_not_show() {
    // Without --phrase, and with --phrase - when standard input is the terminal.
    for arguments in ["address", "address --phrase -"] {
        let command = format!("\"{}\" {arguments}", env!("CARGO_BIN_EXE_qoltanba"));
        let (code, screen) = in_console(&command, "Recovery phrase", fixture());
        assert_eq!(code, 0, "{arguments}: {screen:?}");
        assert!(screen.contains(ADDRESS), "{arguments}: the address is missing: {screen:?}");
        assert!(!screen.contains("abandon"), "{arguments}: the phrase was shown: {screen:?}");
    }
}

#[test]
fn a_wrong_typed_phrase_is_refused_without_showing_it() {
    let command = format!("\"{}\" address", env!("CARGO_BIN_EXE_qoltanba"));
    let (code, screen) = in_console(&command, "Recovery phrase", &fixture().replace("art", "quokka"));
    assert_eq!(code, 1, "{screen:?}");
    assert!(screen.contains("the recovery phrase is not valid"), "{screen:?}");
    assert!(!screen.contains("abandon") && !screen.contains("quokka"), "the phrase was shown: {screen:?}");
}

/// The same check sees text that does show: an ordinary prompt of cmd.exe echoes what is typed.
#[test]
fn the_check_would_notice_echo() {
    let (code, screen) = in_console("cmd.exe /d /c \"set /p WORDS=Words: & echo done\"", "Words:", "visible abandon");
    assert_eq!(code, 0, "{screen:?}");
    assert!(screen.contains("visible abandon"), "{screen:?}");
}
