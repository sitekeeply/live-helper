//! First-run setup for installed services. The web server is available while
//! the isolated Python environments and public model files are being installed.
use crate::{
    data::{env_path, save},
    schedule_warm, App,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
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

const MODELS: &str = include_str!("../packaging/runtime/models.json");

// One frozen executable per target, beside the Rust service. Managed installs
// never look for a Python launcher or a package manager on PATH.
#[derive(Clone)]
pub(crate) struct Runtime {
    pub program: PathBuf,
    pub root: PathBuf,
}

fn packages_present(root: &Path) -> bool {
    let packages = root.join("packages");
    let Some(active) = fs::read(packages.join("active.json"))
        .ok()
        .and_then(|data| {
            serde_json::from_slice::<std::collections::HashMap<String, String>>(&data).ok()
        })
    else {
        return false;
    };
    ["cosy", "gpt"].iter().all(|name| {
        active.get(*name).is_some_and(|key| {
            if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                return false;
            }
            let site = packages.join(name).join(key);
            site.join(".ready").is_file() && site.join("torch/__init__.py").is_file()
        })
    })
}

#[derive(Clone, Serialize)]
pub struct Progress {
    failed: bool,
    message: String,
}

pub struct Setup {
    pub(crate) runtime: Option<Runtime>,
    revision: String,
    progress: Mutex<Option<Progress>>,
}

fn default(key: &str, value: impl AsRef<std::ffi::OsStr>) {
    if env_path(key).is_none() {
        env::set_var(key, value);
    }
}

// Fast check at startup. Content hashes are verified when files are installed.
fn models_present(root: &Path) -> Result<bool> {
    #[derive(Deserialize)]
    struct Model {
        directory: String,
        files: std::collections::HashMap<String, (u64, String)>,
    }
    let models: Vec<Model> = serde_json::from_str(MODELS)?;
    Ok(models.into_iter().all(|model| {
        let dir = root.join(model.directory);
        model.files.into_iter().all(|(name, (size, _))| {
            fs::metadata(dir.join(name)).is_ok_and(|file| file.is_file() && file.len() == size)
        })
    }))
}

impl Setup {
    /// Called before the async runtime starts. Explicit service settings win.
    pub fn configure(managed: bool) -> Result<Self> {
        let home = env_path("TTS_WB_HOME").unwrap_or(env::current_dir()?);
        let root = env::current_dir()?.join(home).join("runtime");
        let mut setup = Setup {
            runtime: None,
            revision: String::new(),
            progress: Mutex::new(None),
        };
        if !managed {
            return Ok(setup);
        }
        let program = env::current_exe()?.with_file_name(if cfg!(windows) {
            "live-helper-runtime.exe"
        } else {
            "live-helper-runtime"
        });
        setup.runtime = Some(Runtime {
            program: program.clone(),
            root: root.clone(),
        });
        if env::var("TTS_WB_INSTALL_ENGINES").as_deref() == Ok("0") {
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
        default("GPT_SOVITS_DIR", &gpt);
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
        hash.update(MODELS);
        if let Ok(mut executable) = fs::File::open(&program) {
            std::io::copy(&mut executable, &mut hash)?;
        }
        hash.update(env::var("TTS_WB_DEVICE")?);
        setup.revision = format!("{:x}", hash.finalize());
        let installed = fs::read(root.join("installed.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<String>(&bytes).ok());
        if installed.as_ref() != Some(&setup.revision)
            || !program.is_file()
            || !packages_present(&root)
            || !models_present(&root)?
            || ![
                ffmpeg,
                reference,
                models.join("fast_langdetect/lid.176.bin"),
                gpt.join("GPT_SoVITS/text/G2PWModel/g2pW.onnx"),
                gpt.join("GPT_SoVITS/TTS_infer_pack/TTS.py"),
                cosy.join("cosyvoice/cli/cosyvoice.py"),
                cosy.join("third_party/Matcha-TTS/matcha/utils/audio.py"),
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

    pub fn retry(a: App) -> bool {
        {
            let mut status = a.setup.progress.lock().unwrap();
            let Some(progress) = status.as_mut().filter(|p| p.failed) else {
                return false;
            };
            progress.failed = false;
            progress.message = "正在重新准备语音引擎".into();
        }
        Self::start(a);
        true
    }

    pub fn start(a: App) {
        if a.setup.status().is_none() {
            schedule_warm(a);
            return;
        }
        tokio::spawn(async move {
            let setup = &a.setup;
            let Some(runtime) = &setup.runtime else {
                return;
            };
            match setup.install(runtime).await {
                Ok(()) => {
                    *setup.progress.lock().unwrap() = None;
                    schedule_warm(a);
                }
                Err(err) => {
                    if let Ok(mut log) = fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(runtime.root.join("install.log"))
                    {
                        let _ = writeln!(log, "{err:#}");
                    }
                    setup.set(
                        "语音引擎安装失败。请检查网络、磁盘空间和 runtime/install.log 后重试。",
                        true,
                    );
                }
            }
        });
    }

    async fn install(&self, runtime: &Runtime) -> Result<()> {
        let root = &runtime.root;
        fs::create_dir_all(root)?;
        let log = fs::File::create(root.join("install.log"))?;
        let mut installer = Command::new(&runtime.program)
            .arg("install")
            .arg(root)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(log)
            .kill_on_drop(true)
            .spawn()
            .context("could not start the bundled live-helper-runtime executable")?;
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
