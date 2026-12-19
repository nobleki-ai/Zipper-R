//! Optional saved passwords, kept encrypted by the operating system: Windows DPAPI (tied to the
//! Windows account), the macOS keychain, or the Linux secret service. Off unless the person turns
//! it on in Settings.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub label: String,
    pub password: String,
}

/// Where the encrypted list lives. On macOS and Linux the system keychain holds it instead of a file.
pub struct Vault {
    #[cfg_attr(not(windows), allow(dead_code))]
    file: PathBuf,
}

fn to_hex(s: &str) -> String {
    s.bytes().map(|b| format!("{b:02x}")).collect()
}

fn from_hex(h: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> = (0..h.len() / 2)
        .map(|i| u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect();
    String::from_utf8(bytes?).ok()
}

fn encode(items: &[Saved]) -> Vec<u8> {
    items
        .iter()
        .map(|s| format!("{}\t{}\n", to_hex(&s.label), to_hex(&s.password)))
        .collect::<String>()
        .into_bytes()
}

fn decode(data: &[u8]) -> Vec<Saved> {
    String::from_utf8_lossy(data)
        .lines()
        .filter_map(|l| {
            let (a, b) = l.split_once('\t')?;
            Some(Saved {
                label: from_hex(a)?,
                password: from_hex(b)?,
            })
        })
        .collect()
}

impl Vault {
    pub fn new(file: &Path) -> Self {
        Self {
            file: file.to_path_buf(),
        }
    }

    /// The saved passwords (an empty list when nothing is stored or it can't be read).
    pub fn list(&self) -> Vec<Saved> {
        self.read().map(|d| decode(&d)).unwrap_or_default()
    }

    pub fn passwords(&self) -> Vec<String> {
        self.list().into_iter().map(|s| s.password).collect()
    }

    /// Remembers a password that opened `label` (an archive name). The same password is stored once.
    pub fn add(&self, label: &str, password: &str) -> Result<(), String> {
        if password.is_empty() {
            return Ok(());
        }
        let mut items = self.list();
        if let Some(existing) = items.iter_mut().find(|s| s.password == password) {
            existing.label = label.to_string();
        } else {
            items.push(Saved {
                label: label.to_string(),
                password: password.to_string(),
            });
        }
        self.write(&encode(&items))
    }

    pub fn remove(&self, index: usize) -> Result<(), String> {
        let mut items = self.list();
        if index < items.len() {
            items.remove(index);
        }
        self.write(&encode(&items))
    }

    pub fn clear(&self) -> Result<(), String> {
        self.erase()
    }
}

#[cfg(windows)]
impl Vault {
    fn read(&self) -> Result<Vec<u8>, String> {
        let blob = std::fs::read(&self.file).map_err(|e| e.to_string())?;
        dpapi(&blob, false)
    }

    fn write(&self, plain: &[u8]) -> Result<(), String> {
        if let Some(dir) = self.file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&self.file, dpapi(plain, true)?).map_err(|e| e.to_string())
    }

    fn erase(&self) -> Result<(), String> {
        match std::fs::remove_file(&self.file) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Encrypts or decrypts with Windows DPAPI, bound to the current Windows account.
#[cfg(windows)]
pub fn dpapi(data: &[u8], encrypt: bool) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let entropy_bytes = b"Zipper-R saved passwords";
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: entropy_bytes.len() as u32,
        pbData: entropy_bytes.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: the blobs point at live buffers for the duration of the call; the output buffer is
    // allocated by Windows, copied, and then released with LocalFree.
    let ok = unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                std::ptr::null(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                &entropy,
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        }
    };
    if ok == 0 {
        return Err(format!(
            "Windows could not {} the data: {}",
            if encrypt { "encrypt" } else { "decrypt" },
            std::io::Error::last_os_error()
        ));
    }
    // SAFETY: on success `out` holds `cbData` bytes at `pbData`.
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec() };
    // SAFETY: the buffer came from the system allocator as documented.
    unsafe { LocalFree(out.pbData as _) };
    Ok(bytes)
}

#[cfg(target_os = "macos")]
impl Vault {
    fn read(&self) -> Result<Vec<u8>, String> {
        let out = std::process::Command::new("security")
            .args([
                "find-generic-password",
                "-s",
                "Zipper-R",
                "-a",
                "saved-passwords",
                "-w",
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err("nothing saved".into());
        }
        from_hex(String::from_utf8_lossy(&out.stdout).trim())
            .map(String::into_bytes)
            .ok_or_else(|| "unreadable".into())
    }

    fn write(&self, plain: &[u8]) -> Result<(), String> {
        let hex = to_hex(&String::from_utf8_lossy(plain));
        let st = std::process::Command::new("security")
            .args([
                "add-generic-password",
                "-U",
                "-s",
                "Zipper-R",
                "-a",
                "saved-passwords",
                "-w",
                &hex,
            ])
            .status()
            .map_err(|e| e.to_string())?;
        st.success()
            .then_some(())
            .ok_or_else(|| "The keychain refused to store the passwords".into())
    }

    fn erase(&self) -> Result<(), String> {
        let _ = std::process::Command::new("security")
            .args([
                "delete-generic-password",
                "-s",
                "Zipper-R",
                "-a",
                "saved-passwords",
            ])
            .status();
        Ok(())
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
impl Vault {
    fn read(&self) -> Result<Vec<u8>, String> {
        let out = std::process::Command::new("secret-tool")
            .args([
                "lookup",
                "service",
                "zipper-r",
                "account",
                "saved-passwords",
            ])
            .output()
            .map_err(|e| format!("secret-tool is not installed: {e}"))?;
        if !out.status.success() {
            return Err("nothing saved".into());
        }
        from_hex(String::from_utf8_lossy(&out.stdout).trim())
            .map(String::into_bytes)
            .ok_or_else(|| "unreadable".into())
    }

    fn write(&self, plain: &[u8]) -> Result<(), String> {
        use std::io::Write;
        let hex = to_hex(&String::from_utf8_lossy(plain));
        let mut child = std::process::Command::new("secret-tool")
            .args([
                "store",
                "--label=Zipper-R saved passwords",
                "service",
                "zipper-r",
                "account",
                "saved-passwords",
            ])
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!("Saved passwords need the 'secret-tool' program (libsecret): {e}")
            })?;
        child
            .stdin
            .take()
            .ok_or("no stdin")?
            .write_all(hex.as_bytes())
            .map_err(|e| e.to_string())?;
        child
            .wait()
            .map_err(|e| e.to_string())?
            .success()
            .then_some(())
            .ok_or_else(|| "The secret service refused to store the passwords".into())
    }

    fn erase(&self) -> Result<(), String> {
        let _ = std::process::Command::new("secret-tool")
            .args(["clear", "service", "zipper-r", "account", "saved-passwords"])
            .status();
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn passwords_are_stored_encrypted_and_can_be_listed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::new(&dir.path().join("passwords.bin"));
        assert!(v.list().is_empty());
        v.add("a.zip", "pässwörd 1").unwrap();
        v.add("b.7z", "second").unwrap();
        v.add("c.rar", "second").unwrap(); // the same password is kept once
        assert_eq!(
            v.list(),
            vec![
                Saved {
                    label: "a.zip".into(),
                    password: "pässwörd 1".into()
                },
                Saved {
                    label: "c.rar".into(),
                    password: "second".into()
                }
            ]
        );
        // Nothing readable is on disk.
        let raw = std::fs::read(dir.path().join("passwords.bin")).unwrap();
        assert!(
            !String::from_utf8_lossy(&raw).contains("second")
                && !raw.windows(6).any(|w| w == b"second")
        );
        assert!(
            !raw.windows(10)
                .any(|w| w == to_hex("second").as_bytes()[..10].to_vec().as_slice())
        );
        v.remove(0).unwrap();
        assert_eq!(v.passwords(), vec!["second".to_string()]);
        v.clear().unwrap();
        assert!(v.list().is_empty());
    }

    #[test]
    fn dpapi_round_trips_and_rejects_tampering() {
        let secret = b"top secret \x00 bytes";
        let blob = dpapi(secret, true).unwrap();
        assert_ne!(blob, secret);
        assert_eq!(dpapi(&blob, false).unwrap(), secret);
        let mut bad = blob.clone();
        let n = bad.len() / 2;
        bad[n] ^= 0xff;
        assert!(dpapi(&bad, false).is_err());
    }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    #[test]
    fn list_format_round_trips_awkward_text() {
        let items = vec![
            Saved {
                label: "tab\there.zip".into(),
                password: "line\nbreak ✓".into(),
            },
            Saved {
                label: "x".into(),
                password: "".into(),
            },
        ];
        assert_eq!(decode(&encode(&items)), items);
    }
}
