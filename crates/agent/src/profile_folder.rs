//! A Windows user's real profile folder, read from the registry by the user's SID.
//! Usually `C:\Users\<name>`, but a re-created user gets `C:\Users\<name>.<COMPUTER>`.
//! Shared with mirai_pty through `#[path]`, so it uses only std and windows-sys.

pub fn profile_folder(user_name: &str) -> String {
    lookup(user_name).unwrap_or_else(|| format!(r"C:\Users\{user_name}"))
}

#[cfg(windows)]
fn lookup(user_name: &str) -> Option<String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows_sys::Win32::Security::{LookupAccountNameW, SID_NAME_USE};
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW};

    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let account = wide(user_name);
    let mut sid = vec![0u8; 256];
    let mut sid_size = sid.len() as u32;
    let mut domain = vec![0u16; 256];
    let mut domain_size = domain.len() as u32;
    let mut sid_kind: SID_NAME_USE = 0;
    let found = unsafe {
        LookupAccountNameW(std::ptr::null(), account.as_ptr(), sid.as_mut_ptr() as _, &mut sid_size, domain.as_mut_ptr(), &mut domain_size, &mut sid_kind)
    };
    if found == 0 {
        return None;
    }
    let mut sid_text_pointer: *mut u16 = std::ptr::null_mut();
    if unsafe { ConvertSidToStringSidW(sid.as_mut_ptr() as _, &mut sid_text_pointer) } == 0 {
        return None;
    }
    let sid_text = unsafe {
        let length = (0..).take_while(|&index| *sid_text_pointer.add(index) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(sid_text_pointer, length));
        LocalFree(sid_text_pointer as _);
        text
    };
    let key = wide(&format!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\{sid_text}"));
    let value_name = wide("ProfileImagePath");
    let mut buffer = vec![0u16; 512];
    let mut buffer_size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value_name.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr() as _,
            &mut buffer_size,
        )
    };
    if status != 0 {
        return None;
    }
    let length = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    let path = String::from_utf16_lossy(&buffer[..length]);
    let path = path.replace("%SystemDrive%", &std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()));
    (!path.is_empty()).then_some(path)
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn current_user_profile_matches_userprofile() {
        let user = std::env::var("USERNAME").unwrap();
        let expected = std::env::var("USERPROFILE").unwrap();
        assert_eq!(super::profile_folder(&user).to_lowercase(), expected.to_lowercase());
    }
}

#[cfg(not(windows))]
fn lookup(_user_name: &str) -> Option<String> {
    None
}
