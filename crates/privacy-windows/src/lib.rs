use privacy_core::{Error, PolicyStore, PolicyValue, PrivacyBackup, PrivacyPolicy};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;

pub fn load_backup(path: &Path) -> Result<PrivacyBackup, Error> {
    let file = File::open(path).map_err(|error| Error(error.to_string()))?;
    let mut bytes = Vec::new();
    file.take(64 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| Error(error.to_string()))?;
    privacy_core::parse_backup(&bytes)
}

pub fn save_backup(path: &Path, backup: &PrivacyBackup) -> Result<(), Error> {
    let bytes = privacy_core::serialize_backup(backup)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0);
    }
    let mut file = options
        .open(path)
        .map_err(|error| Error(error.to_string()))?;
    file.write_all(&bytes)
        .map_err(|error| Error(error.to_string()))?;
    file.sync_all().map_err(|error| Error(error.to_string()))
}

pub fn is_supported_edition(edition: &str) -> bool {
    matches!(
        edition,
        "Professional"
            | "ProfessionalN"
            | "ProfessionalEducation"
            | "ProfessionalWorkstation"
            | "Enterprise"
            | "EnterpriseN"
            | "EnterpriseS"
            | "IoTEnterprise"
            | "IoTEnterpriseS"
            | "Education"
            | "EducationN"
    )
}

fn validate(policy: &PrivacyPolicy) -> Result<(), Error> {
    if privacy_core::policy(policy.id).is_ok_and(|item| item == policy) {
        Ok(())
    } else {
        Err(Error("Policy is outside the built-in catalog.".into()))
    }
}

pub fn supported_edition() -> Result<String, Error> {
    platform::supported_edition()
}

pub fn is_administrator() -> Result<bool, Error> {
    platform::is_administrator()
}

pub fn machine_name() -> Result<String, Error> {
    platform::machine_name()
}

pub fn transparency_enabled() -> bool {
    platform::transparency_enabled()
}

pub struct WindowsPolicyStore {
    _private: (),
}

impl WindowsPolicyStore {
    pub fn new() -> Result<Self, Error> {
        supported_edition()?;
        Ok(Self { _private: () })
    }

    pub fn read(&self, policy: &PrivacyPolicy) -> Result<PolicyValue, Error> {
        validate(policy)?;
        platform::read(policy)
    }
}

impl PolicyStore for WindowsPolicyStore {
    fn read(&self, policy: &PrivacyPolicy) -> Result<PolicyValue, Error> {
        WindowsPolicyStore::read(self, policy)
    }

    fn write(&mut self, _: &PrivacyPolicy, _: &PolicyValue) -> Result<(), Error> {
        Err(Error("Read-only store cannot modify policies.".into()))
    }
}

pub struct WindowsPolicyWriter {
    _private: (),
}

impl WindowsPolicyWriter {
    pub fn new_explicit() -> Result<Self, Error> {
        authorize_write()?;
        Ok(Self { _private: () })
    }

    pub fn read(&self, policy: &PrivacyPolicy) -> Result<PolicyValue, Error> {
        validate(policy)?;
        platform::read(policy)
    }

    pub fn write(&mut self, policy: &PrivacyPolicy, value: i32) -> Result<(), Error> {
        validate(policy)?;
        authorize_write()?;
        platform::write(policy, value)
    }

    pub fn remove(&mut self, policy: &PrivacyPolicy) -> Result<(), Error> {
        validate(policy)?;
        authorize_write()?;
        platform::remove(policy)
    }
}

fn authorize_write() -> Result<(), Error> {
    supported_edition()?;
    if is_administrator()? {
        Ok(())
    } else {
        Err(Error(
            "Policy writes require an elevated administrator token.".into(),
        ))
    }
}

impl PolicyStore for WindowsPolicyWriter {
    fn read(&self, policy: &PrivacyPolicy) -> Result<PolicyValue, Error> {
        WindowsPolicyWriter::read(self, policy)
    }

    fn write(&mut self, policy: &PrivacyPolicy, value: &PolicyValue) -> Result<(), Error> {
        if value.exists {
            WindowsPolicyWriter::write(self, policy, value.value)
        } else {
            self.remove(policy)
        }
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
mod platform {
    use super::*;
    use std::io;
    use std::ptr;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::Security::{
        CheckTokenMembership, CreateWellKnownSid, WinBuiltinAdministratorsSid,
    };
    use windows_sys::Win32::System::Registry::RegFlushKey;
    use windows_sys::Win32::System::SystemInformation::{
        GetNativeSystemInfo, PROCESSOR_ARCHITECTURE_AMD64, SYSTEM_INFO,
    };
    use windows_sys::Win32::System::WindowsProgramming::GetComputerNameW;
    use winreg::enums::*;
    use winreg::{RegKey, RegValue};

    fn failure(error: impl std::fmt::Display) -> Error {
        Error(error.to_string())
    }

    fn hive() -> RegKey {
        RegKey::predef(HKEY_LOCAL_MACHINE)
    }

    fn open(path: &str, access: u32) -> io::Result<RegKey> {
        hive().open_subkey_with_flags(path, access | KEY_WOW64_64KEY)
    }

    pub fn supported_edition() -> Result<String, Error> {
        let mut info = SYSTEM_INFO::default();
        unsafe { GetNativeSystemInfo(&mut info) };
        if unsafe { info.Anonymous.Anonymous.wProcessorArchitecture }
            != PROCESSOR_ARCHITECTURE_AMD64
        {
            return Err(Error("Requires native Windows x64.".into()));
        }
        let version = windows_version::OsVersion::current();
        if (version.major, version.minor, version.build) < (10, 0, 19041)
            || windows_version::is_server()
        {
            return Err(Error(
                "Requires Windows 10 version 2004 or later, or Windows 11; Windows Server is not supported.".into(),
            ));
        }
        let key =
            open(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", KEY_READ).map_err(failure)?;
        let edition: String = key.get_value("EditionID").map_err(failure)?;
        if !is_supported_edition(&edition) {
            return Err(Error(format!("Unsupported Windows edition: {edition}.")));
        }
        Ok(edition)
    }

    pub fn transparency_enabled() -> bool {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let transparency = user
            .open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|key| key.get_value::<u32, _>("EnableTransparency"))
            .unwrap_or(0)
            == 1;
        let high_contrast = user
            .open_subkey(r"Control Panel\Accessibility\HighContrast")
            .and_then(|key| key.get_value::<String, _>("Flags"))
            .ok()
            .and_then(|flags| flags.parse::<u32>().ok())
            .map(|flags| flags & 1 != 0)
            .unwrap_or(true);
        transparency && !high_contrast
    }

    pub fn machine_name() -> Result<String, Error> {
        let mut buffer = [0u16; 256];
        let mut length = buffer.len() as u32;
        if unsafe { GetComputerNameW(buffer.as_mut_ptr(), &mut length) } == 0 {
            return Err(failure(io::Error::last_os_error()));
        }
        String::from_utf16(&buffer[..length as usize]).map_err(failure)
    }

    pub fn is_administrator() -> Result<bool, Error> {
        let mut sid = [0u32; 17];
        let mut size = std::mem::size_of_val(&sid) as u32;
        let result = unsafe {
            CreateWellKnownSid(
                WinBuiltinAdministratorsSid,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if result == 0 {
            return Err(failure(io::Error::last_os_error()));
        }
        let mut member = 0;
        let result =
            unsafe { CheckTokenMembership(ptr::null_mut(), sid.as_mut_ptr().cast(), &mut member) };
        if result == 0 {
            return Err(failure(io::Error::last_os_error()));
        }
        Ok(member != 0)
    }

    pub fn read(policy: &PrivacyPolicy) -> Result<PolicyValue, Error> {
        let key = match open(policy.key, KEY_READ) {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(PolicyValue {
                    exists: false,
                    value: 0,
                })
            }
            Err(error) => return Err(failure(error)),
        };
        let raw = match key.get_raw_value(policy.name) {
            Ok(value) => value,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(PolicyValue {
                    exists: false,
                    value: 0,
                })
            }
            Err(error) => return Err(failure(error)),
        };
        if raw.vtype != REG_DWORD || raw.bytes.len() != 4 {
            return Err(Error(format!(
                "{} has an unexpected registry type or DWORD size; refusing conversion.",
                policy.id
            )));
        }
        let bytes: [u8; 4] = raw.bytes.as_ref().try_into().map_err(failure)?;
        Ok(PolicyValue {
            exists: true,
            value: i32::from_le_bytes(bytes),
        })
    }

    fn flush(key: &RegKey) -> Result<(), Error> {
        let status = unsafe { RegFlushKey(key.raw_handle()) };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(failure(io::Error::from_raw_os_error(status as i32)))
        }
    }

    pub fn write(policy: &PrivacyPolicy, value: i32) -> Result<(), Error> {
        let (key, _) = hive()
            .create_subkey_with_flags(policy.key, KEY_WRITE | KEY_QUERY_VALUE | KEY_WOW64_64KEY)
            .map_err(failure)?;
        let raw = RegValue {
            bytes: value.to_le_bytes().to_vec().into(),
            vtype: REG_DWORD,
        };
        key.set_raw_value(policy.name, &raw).map_err(failure)?;
        flush(&key)
    }

    pub fn remove(policy: &PrivacyPolicy) -> Result<(), Error> {
        let key = match open(policy.key, KEY_SET_VALUE | KEY_QUERY_VALUE) {
            Ok(key) => key,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(failure(error)),
        };
        match key.delete_value(policy.name) {
            Ok(()) => flush(&key),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(failure(error)),
        }
    }
}

#[cfg(not(all(windows, target_arch = "x86_64")))]
mod platform {
    use super::*;

    fn unsupported<T>() -> Result<T, Error> {
        Err(Error("Requires native Windows x64.".into()))
    }

    pub fn supported_edition() -> Result<String, Error> {
        unsupported()
    }
    pub fn is_administrator() -> Result<bool, Error> {
        unsupported()
    }
    pub fn machine_name() -> Result<String, Error> {
        unsupported()
    }
    pub fn transparency_enabled() -> bool {
        false
    }
    pub fn read(_: &PrivacyPolicy) -> Result<PolicyValue, Error> {
        unsupported()
    }
    pub fn write(_: &PrivacyPolicy, _: i32) -> Result<(), Error> {
        unsupported()
    }
    pub fn remove(_: &PrivacyPolicy) -> Result<(), Error> {
        unsupported()
    }
}
