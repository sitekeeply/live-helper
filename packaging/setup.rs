//! One-click entry point. Reuse the exact MSI or archive install logic, including upgrades.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{self, Command},
    time::{SystemTime, UNIX_EPOCH},
};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run() -> io::Result<()> {
    let flag = env::args_os().nth(1).unwrap_or_default();
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let dir = env::temp_dir().join(format!(
        "live-helper-{}-{}",
        process::id(),
        stamp.as_nanos()
    ));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(false).create(&dir)?;
    let scratch = Scratch(dir);
    install(&scratch.0, flag == "--check", flag == "--quiet")
}

#[cfg(windows)]
fn install(dir: &Path, check: bool, quiet: bool) -> io::Result<()> {
    let bytes = include_bytes!(env!("LIVE_HELPER_MSI"));
    if !bytes.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        return Err(io::Error::other("Invalid MSI payload"));
    }
    if check {
        return Ok(());
    }
    let path = dir.join("LiveHelper.msi");
    fs::write(&path, bytes)?;
    let system = env::var_os("SystemRoot").ok_or_else(|| io::Error::other("Missing SystemRoot"))?;
    let status = Command::new(PathBuf::from(system).join("System32/msiexec.exe"))
        .arg("/i")
        .arg(path)
        .arg(if quiet { "/qn" } else { "/passive" })
        .arg("/norestart")
        .status()?;
    match status.code() {
        Some(0 | 3010) => Ok(()),
        _ => Err(io::Error::other(format!("Windows Installer: {status}"))),
    }
}

#[cfg(unix)]
fn install(dir: &Path, check: bool, quiet: bool) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    macro_rules! write_files {
        ($($file:literal),* $(,)?) => {
            $(fs::write(dir.join($file), include_bytes!(concat!(env!("LIVE_HELPER_STAGE"), "/", $file)))?;)*
        };
    }
    write_files!(
        "tts-workbench",
        "live-helper-runtime",
        "env.example",
        "LICENSE",
        "README.md",
        "README.zh-CN.md"
    );
    for name in ["tts-workbench", "live-helper-runtime"] {
        fs::set_permissions(dir.join(name), fs::Permissions::from_mode(0o700))?;
    }
    let status = if check {
        Command::new(dir.join("live-helper-runtime"))
            .arg("check")
            .env("PATH", "")
            .status()?
    } else {
        Command::new("/bin/sh")
            .arg("-c")
            .arg(include_str!("install.sh"))
            .arg(dir.join("install.sh"))
            .status()?
    };
    if !status.success() {
        return Err(io::Error::other(format!("Install failed: {status}")));
    }
    if cfg!(target_os = "macos") && !check && !quiet {
        let _ = Command::new("/usr/bin/open")
            .arg("http://127.0.0.1:7860")
            .spawn();
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        eprintln!("Live Helper: {err}");
        if !env::args_os().any(|arg| arg == "--quiet" || arg == "--check") {
            #[cfg(target_os = "macos")]
            let _ = Command::new("/usr/bin/osascript")
                .args([
                    "-e",
                    r#"display alert "Live Helper installation failed" as critical"#,
                ])
                .status();
            #[cfg(windows)]
            {
                #[link(name = "user32")]
                extern "system" {
                    fn MessageBoxW(
                        hwnd: isize,
                        text: *const u16,
                        title: *const u16,
                        kind: u32,
                    ) -> i32;
                }
                let text: Vec<u16> = format!("Installation failed: {err}\0")
                    .encode_utf16()
                    .collect();
                let title: Vec<u16> = "Live Helper\0".encode_utf16().collect();
                // Both strings are NUL-terminated and live through this synchronous call.
                unsafe {
                    MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x10);
                }
            }
        }
        process::exit(1);
    }
}
