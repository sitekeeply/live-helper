//! First-run setup for installed services. The web server is available while
//! the isolated Python environments and public model files are being installed.
use crate::{
    data::{env_path, save},
    schedule_warm, App,
};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Mutex,
};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
};

const INSTALLER: [(&str, &str); 5] = [
    (
        "install.py",
        include_str!("../packaging/runtime/install.py"),
    ),
    (
        "models.json",
        include_str!("../packaging/runtime/models.json"),
    ),
    ("cosy.txt", include_str!("../packaging/runtime/cosy.txt")),
    ("gpt.txt", include_str!("../packaging/runtime/gpt.txt")),
    ("build.txt", include_str!("../packaging/runtime/build.txt")),
];

#[derive(Clone, Serialize)]
pub struct Progress {
    failed: bool,
    message: String,
}

pub struct Setup {
    root: PathBuf,
    revision: String,
    progress: Mutex<Option<Progress>>,
}

fn default(key: &str, value: impl AsRef<std::ffi::OsStr>) {
    if env_path(key).is_none() {
        env::set_var(key, value);
    }
}

fn python(root: &Path) -> PathBuf {
    root.join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    })
}

impl Setup {
    /// Called before the async runtime starts. Explicit service settings win.
    pub fn configure(managed: bool) -> Result<Self> {
        let home = env_path("TTS_WB_HOME").unwrap_or(env::current_dir()?);
        let root = env::current_dir()?.join(home).join("runtime");
        let mut setup = Setup {
            root: root.clone(),
            revision: String::new(),
            progress: Mutex::new(None),
        };
        if !managed || env::var("TTS_WB_INSTALL_ENGINES").as_deref() == Ok("0") {
            return Ok(setup);
        }

        let cosy = root.join("CosyVoice");
        let gpt = root.join("GPT-SoVITS");
        let models = gpt.join("GPT_SoVITS/pretrained_models");
        let reference = cosy.join("asset/zero_shot_prompt.wav");
        let ffmpeg = root.join("bin").join(if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        });
        default("COSYVOICE_DIR", &cosy);
        default("COSYVOICE_PYTHON", python(&root.join("cosy")));
        default("GPT_SOVITS_DIR", &gpt);
        default("GPT_SOVITS_PYTHON", python(&root.join("gpt")));
        default("GPT_T2S_WEIGHTS", models.join("s1v3.ckpt"));
        default("GPT_VITS_WEIGHTS", models.join("v2Pro/s2Gv2ProPlus.pth"));
        default("TTS_WB_COSY_REF", &reference);
        if env_path("TTS_WB_GPT_REF").is_none() {
            default("TTS_WB_GPT_REF", &reference);
            default("TTS_WB_GPT_REF_TEXT", "希望你以后能够做的比我还好呦。");
        }
        default("TTS_WB_DEVICE", "auto");
        default("FFMPEG", &ffmpeg);
        default("NLTK_DATA", root.join("nltk_data"));

        let mut hash = Sha256::new();
        for (_, contents) in INSTALLER {
            hash.update(contents);
        }
        hash.update(env::var("TTS_WB_DEVICE")?);
        setup.revision = format!("{:x}", hash.finalize());
        let installed = fs::read(root.join("installed.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok());
        if installed.as_ref() != Some(&setup.revision)
            || ![
                ffmpeg,
                reference,
                python(&root.join("cosy")),
                python(&root.join("gpt")),
                models.join("s1v3.ckpt"),
                models.join("v2Pro/s2Gv2ProPlus.pth"),
                cosy.join("pretrained_models/Fun-CosyVoice3-0.5B/llm.pt"),
            ]
            .iter()
            .all(|f| f.is_file())
        {
            setup.set("正在准备语音引擎，首次安装需要联网下载模型", false);
        }
        Ok(setup)
    }

    pub fn status(&self) -> Option<Progress> {
        self.progress.lock().unwrap().clone()
    }

    fn set(&self, message: &str, failed: bool) {
        *self.progress.lock().unwrap() = Some(Progress {
            message: message.to_owned(),
            failed,
        });
    }

    pub fn start(a: App) {
        if a.setup.status().is_none() {
            schedule_warm(a);
            return;
        }
        tokio::spawn(async move {
            let setup = &a.setup;
            match setup.install().await {
                Ok(()) => {
                    *setup.progress.lock().unwrap() = None;
                    schedule_warm(a);
                }
                Err(err) => {
                    if let Ok(mut log) = fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(setup.root.join("install.log"))
                    {
                        let _ = writeln!(log, "{err:#}");
                    }
                    setup.set("语音引擎安装失败，请检查网络、磁盘和 runtime/install.log，重启服务后将自动重试。", true);
                }
            }
        });
    }

    async fn install(&self) -> Result<()> {
        let root = &self.root;
        fs::create_dir_all(root)?;
        let tmp = tempfile::tempdir_in(root)?;
        for (name, contents) in INSTALLER {
            fs::write(tmp.path().join(name), contents)?;
        }
        let bundled =
            env::current_exe()?.with_file_name(if cfg!(windows) { "uv.exe" } else { "uv" });
        let uv = if bundled.is_file() {
            bundled
        } else {
            "uv".into()
        };
        let log = fs::File::create(root.join("install.log"))?;
        let mut installer = Command::new(&uv)
            .args([
                "run",
                "--no-config",
                "--no-project",
                "--managed-python",
                "--python",
                "3.10",
                "--",
            ])
            .arg("python")
            .arg("-u")
            .arg(tmp.path().join("install.py"))
            .arg(&uv)
            .arg(root)
            .env("UV_CACHE_DIR", root.join("cache"))
            .env("UV_PYTHON_INSTALL_DIR", root.join("python"))
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log)
            .kill_on_drop(true)
            .spawn()
            .context("could not start the bundled uv installer")?;
        let mut lines =
            BufReader::new(installer.stdout.take().context("installer output")?).lines();
        while let Some(line) = lines.next_line().await? {
            if let Some(message) = line.strip_prefix("progress:") {
                self.set(message, false);
            }
        }
        let status = installer.wait().await?;
        if !status.success() {
            bail!("engine installation exited with {status}");
        }
        save(root, "installed.json", &self.revision)
    }
}
