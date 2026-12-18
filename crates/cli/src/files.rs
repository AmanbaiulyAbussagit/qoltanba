//! Files that hold a recovery phrase or a signed text: who else on the computer can open them.
use std::{fs::File, io, path::Path};

/// Creates `path`, which must not exist yet, so that only the current user can open it.
///
/// Unix: mode 0600. Windows: a protected access list that names the current user, SYSTEM and the
/// administrators, as OpenSSH requires for private keys. Without it a new file inherits the list of its
/// folder, and a folder such as `C:\work` lets every user of the computer read what is in it.
pub fn create_private(path: &Path) -> io::Result<File> {
    imp::create_private(path)
}

/// Who besides the current user, SYSTEM and the administrators may read the file: names for a warning.
/// Empty if nobody.
pub fn other_readers(path: &Path) -> io::Result<Vec<String>> {
    imp::other_readers(path)
}

/// True if `path` would be inside a git working tree, where `git add .` could publish it.
pub fn inside_git_repository(path: &Path) -> bool {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    absolute.ancestors().skip(1).any(|folder| folder.join(".git").exists())
}

#[cfg(unix)]
mod imp {
    use std::{fs::File, io, os::unix::fs::OpenOptionsExt, os::unix::fs::PermissionsExt, path::Path};

    pub fn create_private(path: &Path) -> io::Result<File> {
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
    }

    pub fn other_readers(path: &Path) -> io::Result<Vec<String>> {
        let mode = std::fs::metadata(path)?.permissions().mode();
        let mut readers = Vec::new();
        if mode & 0o040 != 0 {
            readers.push("its group".to_owned());
        }
        if mode & 0o004 != 0 {
            readers.push("all users".to_owned());
        }
        Ok(readers)
    }
}

#[cfg(windows)]
pub(crate) mod imp {
    use std::{
        ffi::OsStr,
        fs::File,
        io,
        os::windows::{ffi::OsStrExt, io::FromRawHandle},
        path::Path,
        ptr::null_mut,
    };
    use windows_sys::Win32::{
        Foundation::{
            CloseHandle, LocalFree, ERROR_SUCCESS, GENERIC_ALL, GENERIC_READ, GENERIC_WRITE, HANDLE,
            INVALID_HANDLE_VALUE,
        },
        Security::{
            AclSizeInformation,
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW,
                SDDL_REVISION_1, SE_FILE_OBJECT,
            },
            GetAce, GetAclInformation, GetTokenInformation, TokenUser, ACCESS_ALLOWED_ACE, ACE_HEADER, ACL,
            ACL_SIZE_INFORMATION, DACL_SECURITY_INFORMATION, INHERIT_ONLY_ACE, PSECURITY_DESCRIPTOR, PSID,
            SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        },
        Storage::FileSystem::{CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, FILE_READ_DATA},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
    const SYSTEM: &str = "S-1-5-18";
    const ADMINISTRATORS: &str = "S-1-5-32-544";

    pub(crate) fn wide(text: &OsStr) -> Vec<u16> {
        text.encode_wide().chain([0]).collect()
    }

    /// Frees memory that Windows allocated with LocalAlloc.
    struct Local(*mut core::ffi::c_void);
    impl Drop for Local {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { LocalFree(self.0) };
            }
        }
    }

    fn sid_string(sid: PSID) -> io::Result<String> {
        let mut text = null_mut();
        if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let text = Local(text.cast());
        let start = text.0 as *const u16;
        let len = (0..).take_while(|&i| unsafe { *start.add(i) } != 0).count();
        Ok(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(start, len) }))
    }

    /// The SID of the user this process runs as, like S-1-5-21-…-1001.
    pub(crate) fn current_user() -> io::Result<String> {
        let mut token: HANDLE = null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut needed = 0u32;
        unsafe { GetTokenInformation(token, TokenUser, null_mut(), 0, &mut needed) };
        // u64 keeps the buffer aligned for TOKEN_USER.
        let mut buffer = vec![0u64; (needed as usize).div_ceil(8).max(1)];
        let ok = unsafe { GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), needed, &mut needed) };
        let error = io::Error::last_os_error();
        unsafe { CloseHandle(token) };
        if ok == 0 {
            return Err(error);
        }
        let user = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
        sid_string(user.User.Sid)
    }

    pub fn create_private(path: &Path) -> io::Result<File> {
        // P: do not inherit from the folder. FA: full access, for these three only.
        let sddl = format!("D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;FA;;;{})", current_user()?);
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide(OsStr::new(&sddl)).as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let descriptor = Local(descriptor);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        };
        // The list is a part of the creation, so there is no moment when the file exists with other rights.
        let handle = unsafe {
            CreateFileW(
                wide(path.as_os_str()).as_ptr(),
                GENERIC_WRITE,
                0,
                &attributes,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(unsafe { File::from_raw_handle(handle) })
    }

    pub fn other_readers(path: &Path) -> io::Result<Vec<String>> {
        let mut dacl: *mut ACL = null_mut();
        let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
        let status = unsafe {
            GetNamedSecurityInfoW(
                wide(path.as_os_str()).as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut descriptor,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let _descriptor = Local(descriptor);
        if dacl.is_null() {
            // No list at all: everybody has every right.
            return Ok(vec!["everyone".to_owned()]);
        }
        let mut size = ACL_SIZE_INFORMATION { AceCount: 0, AclBytesInUse: 0, AclBytesFree: 0 };
        let ok = unsafe {
            GetAclInformation(
                dacl,
                (&raw mut size).cast(),
                size_of::<ACL_SIZE_INFORMATION>() as u32,
                AclSizeInformation,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let me = current_user()?;
        let mut readers = Vec::new();
        for index in 0..size.AceCount {
            let mut ace = null_mut();
            if unsafe { GetAce(dacl, index, &mut ace) } == 0 {
                return Err(io::Error::last_os_error());
            }
            let header = unsafe { &*(ace as *const ACE_HEADER) };
            if header.AceType != ACCESS_ALLOWED_ACE_TYPE || header.AceFlags & INHERIT_ONLY_ACE as u8 != 0 {
                continue;
            }
            let allowed = unsafe { &*(ace as *const ACCESS_ALLOWED_ACE) };
            if allowed.Mask & (FILE_READ_DATA | GENERIC_READ | GENERIC_ALL) == 0 {
                continue;
            }
            let sid = sid_string((&raw const allowed.SidStart).cast_mut().cast())?;
            if sid != me && sid != SYSTEM && sid != ADMINISTRATORS {
                readers.push(name(&sid));
            }
        }
        readers.dedup();
        Ok(readers)
    }

    /// Well-known groups by name, anything else by its SID.
    fn name(sid: &str) -> String {
        let known = match sid {
            "S-1-1-0" => "Everyone",
            "S-1-5-11" => "Authenticated Users",
            "S-1-5-32-545" => "Users",
            "S-1-5-32-546" => "Guests",
            "S-1-5-7" => "Anonymous",
            "S-1-5-4" => "Interactive",
            "S-1-3-0" => "Creator Owner",
            _ => return sid.to_owned(),
        };
        format!("{known} ({sid})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn scratch(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("qoltanba-files-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_private_file_has_no_other_readers_and_is_never_overwritten() {
        let folder = scratch("private");
        let path = folder.join("phrase.txt");
        create_private(&path).unwrap().write_all(b"secret\n").unwrap();
        assert_eq!(other_readers(&path).unwrap(), Vec::<String>::new());
        assert_eq!(create_private(&path).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).unwrap(), b"secret\n");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_file_that_others_can_read_is_noticed() {
        let folder = scratch("open");
        let path = folder.join("phrase.txt");
        std::fs::write(&path, b"secret\n").unwrap();
        open_to_everyone(&path);
        let readers = other_readers(&path).unwrap();
        assert!(!readers.is_empty(), "{readers:?}");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    fn open_to_everyone(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    #[cfg(windows)]
    fn open_to_everyone(path: &Path) {
        use windows_sys::Win32::Security::Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, SetNamedSecurityInfoW, SDDL_REVISION_1,
            SE_FILE_OBJECT,
        };
        use windows_sys::Win32::Security::{
            GetSecurityDescriptorDacl, DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
        };
        let sddl = format!("D:P(A;;FR;;;WD)(A;;FA;;;{})", imp::current_user().unwrap());
        let mut descriptor = std::ptr::null_mut();
        let (mut present, mut dacl, mut defaulted) = (0, std::ptr::null_mut(), 0);
        unsafe {
            let wide = imp::wide(std::ffi::OsStr::new(&sddl));
            assert_ne!(
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    wide.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    std::ptr::null_mut()
                ),
                0
            );
            assert_ne!(GetSecurityDescriptorDacl(descriptor, &mut present, &mut dacl, &mut defaulted), 0);
            let status = SetNamedSecurityInfoW(
                imp::wide(path.as_os_str()).as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                dacl,
                std::ptr::null(),
            );
            windows_sys::Win32::Foundation::LocalFree(descriptor);
            assert_eq!(status, 0);
        }
    }

    #[test]
    fn git_working_trees_are_recognised() {
        let folder = scratch("git");
        std::fs::create_dir_all(folder.join("repo/.git")).unwrap();
        std::fs::create_dir_all(folder.join("repo/sub")).unwrap();
        assert!(inside_git_repository(&folder.join("repo/sub/phrase.txt")));
        assert!(inside_git_repository(&folder.join("repo/phrase.txt")));
        assert!(!inside_git_repository(&folder.join("phrase.txt")));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
