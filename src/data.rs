use anyhow::{anyhow, bail, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub const EMOTIONS: [(&str, &str); 5] = [
    ("亲切", "请用亲切有活力的语气说，语速适中。"),
    ("开心", "请用兴奋活泼、亲切有活力的语气说，语速适中偏快。"),
    ("安慰", "请用温和安慰、亲切耐心的语气说，语速稍慢。"),
    ("认真", "请用认真、可信、条理清楚的语气说，语速适中。"),
    ("兴奋", "请用非常兴奋、充满感染力的语气说，语速稍快。"),
];
fn one() -> f64 {
    1.0
}
fn temp() -> f64 {
    0.9
}
fn rep() -> f64 {
    1.1
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Voice {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub engine: String,
    #[serde(rename = "ref", default)]
    pub reference: String,
    #[serde(default)]
    pub ref_text: String,
    #[serde(default)]
    pub instruct: String,
    #[serde(default = "one")]
    pub speed: f64,
    #[serde(default = "temp")]
    pub temperature: f64,
    #[serde(default = "one")]
    pub top_p: f64,
    #[serde(default = "rep")]
    pub repetition_penalty: f64,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub gpt_weights: String,
    #[serde(default)]
    pub vits_weights: String,
}
impl Voice {
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 100
            || !identifier(&self.id)
            || !identifier(&self.engine)
        {
            bail!("invalid voice")
        }
        if !(0.25..=4.).contains(&self.speed)
            || !(0.01..=2.).contains(&self.temperature)
            || !(0.01..=1.).contains(&self.top_p)
            || !(0.1..=3.).contains(&self.repetition_penalty)
            || [&self.ref_text, &self.instruct, &self.note]
                .iter()
                .any(|s| s.chars().count() > 2000)
        {
            bail!("invalid parameters")
        }
        Ok(())
    }
}
pub fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}
fn filename(s: &str) -> bool {
    !s.is_empty()
        && s.len() < 256
        && !s.starts_with('.')
        && !s.contains("..")
        && s.chars().all(|c| c.is_alphanumeric() || "._- ".contains(c))
        && s.trim() == s
}
pub fn wavname(s: &str) -> bool {
    filename(s) && s.to_ascii_lowercase().ends_with(".wav")
}
pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}
pub fn env_path(k: &str) -> Option<PathBuf> {
    env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from)
}
fn joined(root: &Path, name: &str) -> Option<PathBuf> {
    if !filename(name) {
        return None;
    }
    let root = root.canonicalize().ok()?;
    let path = root.join(name).canonicalize().ok()?;
    (path.starts_with(&root) && path.is_file()).then_some(path)
}
#[derive(Clone)]
pub struct Paths {
    pub data: PathBuf,
    pub refs: PathBuf,
    pub outputs: PathBuf,
    pub weights: PathBuf,
    pub configured: Vec<(&'static str, &'static str, PathBuf)>,
}
impl Paths {
    pub fn new() -> Result<Self> {
        let base = env_path("TTS_WB_HOME").unwrap_or(env::current_dir()?);
        let data = base.join("data");
        fs::create_dir_all(&data)?;
        let data = data.canonicalize()?;
        let refs = data.join("refs");
        let outputs = data.join("outputs");
        let weights = env_path("TTS_WB_WEIGHTS_DIR").unwrap_or_else(|| data.join("weights"));
        for p in [&refs, &outputs, &weights] {
            fs::create_dir_all(p)?
        }
        let mut configured = vec![];
        for (key, name, p) in [
            (
                "default-cosy",
                "CosyVoice 默认参考",
                env_path("TTS_WB_COSY_REF"),
            ),
            (
                "builtin-cosy",
                "CosyVoice 自带参考",
                env_path("COSYVOICE_DIR").map(|p| p.join("asset/zero_shot_prompt.wav")),
            ),
            ("default-gpt", "GPT 默认参考", env_path("TTS_WB_GPT_REF")),
        ] {
            if let Some(p) = p {
                // A managed installation may create the reference after HTTP startup.
                configured.push((key, name, p.canonicalize().unwrap_or(p)));
            }
        }
        Ok(Self {
            data,
            refs,
            outputs,
            weights,
            configured,
        })
    }
    pub fn resolve_ref(&self, id: &str) -> Option<PathBuf> {
        self.configured
            .iter()
            .find(|(key, _, _)| *key == id)
            .and_then(|r| r.2.canonicalize().ok().filter(|p| p.is_file()))
            .or_else(|| {
                if wavname(id) {
                    joined(&self.refs, id)
                } else {
                    None
                }
            })
    }
    pub fn audio_out(&self, id: &str) -> Option<PathBuf> {
        if wavname(id) {
            joined(&self.outputs, id)
        } else {
            None
        }
    }
    pub fn ref_list(&self) -> Vec<serde_json::Value> {
        let mut out: Vec<_> = self
            .configured
            .iter()
            .filter(|(_, _, path)| path.is_file())
            .map(|(id, n, _)| serde_json::json!({"name":n,"path":id}))
            .collect();
        let mut entries: Vec<_> = fs::read_dir(&self.refs)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| f.file_name().into_string().ok())
            .filter(|n| wavname(n) && joined(&self.refs, n).is_some())
            .collect();
        entries.sort();
        out.extend(
            entries
                .into_iter()
                .map(|n| serde_json::json!({"name":n.trim_end_matches(".wav"),"path":n})),
        );
        out
    }
    pub fn weight(&self, s: &str, kind: &str) -> Option<PathBuf> {
        if s.is_empty() {
            return None;
        }
        let ext = if kind == "gpt" { ".ckpt" } else { ".pth" };
        if !s.to_ascii_lowercase().ends_with(ext) {
            return None;
        }
        joined(&self.weights, s)
    }
    fn migrate_ref(&self, s: &str) -> String {
        if self.resolve_ref(s).is_some()
            || ["default-cosy", "builtin-cosy", "default-gpt"].contains(&s)
        {
            return s.into();
        }
        if Path::new(s).is_absolute() {
            if let Ok(p) = Path::new(s).canonicalize() {
                if let Some((k, _, _)) = self.configured.iter().find(|x| x.2 == p) {
                    return (*k).to_string();
                }
                if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
                    if joined(&self.refs, n).as_ref() == Some(&p) {
                        return n.into();
                    }
                }
            }
        }
        String::new()
    }
    fn migrate_weight(&self, s: &str, kind: &str) -> String {
        if s.is_empty() || self.weight(s, kind).is_some() {
            return s.into();
        }
        if let Ok(p) = Path::new(s).canonicalize() {
            if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
                if self.weight(n, kind).as_ref() == Some(&p) {
                    return n.into();
                }
            }
        }
        String::new()
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub preload_cosy: bool,
    pub preload_gpt: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            preload_cosy: true,
            preload_gpt: true,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Item {
    pub file: String,
    pub text: String,
    // Older history entries have only the user-facing name, not the preset ID.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voice_id: String,
    pub voice: String,
    pub emotion: String,
    pub time: String,
    pub gen_s: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switch_s: Option<f64>,
}
pub struct Db {
    pub voices: Vec<Voice>,
    pub links: Vec<crate::links::Link>,
    pub history: Vec<Item>,
    pub history_version: String,
    pub settings: Settings,
}
fn read<T: DeserializeOwned>(p: &Path, default: T) -> Result<T> {
    match fs::read(p) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)
            .context("invalid saved JSON; original not overwritten")?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(default),
        Err(e) => Err(e.into()),
    }
}
pub fn save<T: Serialize + ?Sized>(dir: &Path, file: &str, data: &T) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut tmp, data)?;
    tmp.write_all(b"\n")?;
    tmp.as_file_mut().sync_all()?;
    tmp.persist(dir.join(file))
        .map_err(|_| anyhow!("cannot commit local data"))?;
    Ok(())
}
impl Db {
    /// The caller holds the same DB lock as generation. Only move files named by
    /// stored entries, never an arbitrary client path or all files in outputs/.
    pub fn delete_history(&mut self, paths: &Paths, file: Option<&str>) -> Result<usize> {
        let (removed, remaining): (Vec<_>, Vec<_>) = self
            .history
            .iter()
            .partition(|item| file.is_none_or(|name| item.file == name));
        let count = removed.len();
        if count == 0 {
            return Ok(0);
        }

        // Renames on the same filesystem are reversible until history.json commits.
        // A WAV that is already missing should not leave an undeletable entry.
        if !fs::symlink_metadata(&paths.outputs)?.is_dir() {
            bail!("invalid output directory");
        }
        let staging = tempfile::tempdir_in(&paths.outputs)?;
        let mut moved = Vec::new();
        let result = (|| -> Result<()> {
            for item in removed {
                if !wavname(&item.file) {
                    bail!("invalid history file");
                }
                let src = paths.outputs.join(&item.file);
                match fs::symlink_metadata(&src) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Ok(meta) if meta.is_file() => {}
                    _ => bail!("invalid output file"),
                }
                if paths.configured.iter().any(|(_, _, path)| {
                    path == &src || path.canonicalize().ok().as_ref() == Some(&src)
                }) {
                    bail!("output in use as a reference");
                }
                let dst = staging.path().join(&item.file);
                fs::rename(&src, &dst)?;
                moved.push((src, dst));
            }
            save(&paths.data, "history.json", &remaining)
        })();
        if let Err(error) = result {
            // Keep any unrestored files for recovery even if a rollback itself fails.
            let dir = staging.keep();
            for (src, dst) in moved {
                let _ = fs::rename(dst, src);
            }
            let _ = fs::remove_dir(dir);
            return Err(error);
        }
        self.history
            .retain(|item| file.is_some_and(|name| item.file != name));
        self.history_version = id();
        staging.close()?;
        Ok(count)
    }

    pub fn load(p: &Paths) -> Result<Self> {
        // A fresh managed install uses the public CosyVoice sample as its
        // default. Avoid two identical presets, keeping both reference keys
        // available to existing voices and installations with custom samples.
        let same_sample = env_path("COSYVOICE_DIR").is_some_and(|dir| {
            env_path("TTS_WB_COSY_REF") == Some(dir.join("asset/zero_shot_prompt.wav"))
        });
        let mut defaults = vec![];
        for (id, n, e, r) in [
            ("opt1", "CosyVoice 默认音色", "cosyvoice", "default-cosy"),
            ("gptv2", "GPT 默认音色", "gpt-sovits", "default-gpt"),
            (
                "cosy-builtin",
                "CosyVoice 自带音色",
                "cosyvoice",
                "builtin-cosy",
            ),
        ] {
            if same_sample && r == "builtin-cosy" {
                continue;
            }
            defaults.push(Voice {
                id: id.into(),
                name: n.into(),
                engine: e.into(),
                reference: r.into(),
                ref_text: if e == "gpt-sovits" {
                    env::var("TTS_WB_GPT_REF_TEXT").unwrap_or_default()
                } else {
                    String::new()
                },
                instruct: if e == "cosyvoice" {
                    EMOTIONS[0].1.into()
                } else {
                    String::new()
                },
                speed: 1.,
                temperature: 0.9,
                top_p: 1.,
                repetition_penalty: 1.1,
                note: String::new(),
                gpt_weights: String::new(),
                vits_weights: String::new(),
            })
        }
        let mut voices: Vec<Voice> = read(&p.data.join("voices.json"), defaults)?;
        for v in &mut voices {
            v.reference = p.migrate_ref(&v.reference);
            v.gpt_weights = p.migrate_weight(&v.gpt_weights, "gpt");
            v.vits_weights = p.migrate_weight(&v.vits_weights, "vits");
        }
        let history: Vec<Item> = read(&p.data.join("history.json"), vec![])?;
        let settings = read(&p.data.join("settings.json"), Settings::default())?;
        Ok(Self {
            links: read(&p.data.join("links.json"), vec![])?,
            voices,
            history: history.into_iter().filter(|i| wavname(&i.file)).collect(),
            history_version: id(),
            settings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn history_fixture() -> (tempfile::TempDir, Paths, Db) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths {
            data: dir.path().to_owned(),
            outputs: dir.path().join("outputs"),
            refs: dir.path().join("refs"),
            weights: dir.path().join("weights"),
            configured: vec![],
        };
        fs::create_dir(&paths.outputs).unwrap();
        let mut db = Db::load(&paths).unwrap();
        for i in 0..52 {
            let file = format!("录音-{i}.wav");
            fs::write(paths.outputs.join(&file), b"test").unwrap();
            db.history.push(Item {
                file,
                text: "你好".into(),
                voice_id: String::new(),
                voice: "测试".into(),
                emotion: "亲切".into(),
                time: "01-01 00:00".into(),
                gen_s: 1.,
                switch_s: None,
            });
        }
        (dir, paths, db)
    }

    #[test]
    fn deleting_history_persists_and_clears_beyond_the_visible_page() {
        let (_dir, paths, mut db) = history_fixture();
        let first = "录音-0.wav";
        assert_eq!(db.delete_history(&paths, Some(first)).unwrap(), 1);
        assert!(!paths.outputs.join(first).exists());
        let mut db = Db::load(&paths).unwrap();
        assert_eq!(db.history.len(), 51);
        assert_eq!(db.delete_history(&paths, None).unwrap(), 51);
        assert!(Db::load(&paths).unwrap().history.is_empty());
        assert_eq!(fs::read_dir(&paths.outputs).unwrap().count(), 0);
    }

    #[test]
    fn failed_history_write_restores_staged_audio() {
        let (_dir, paths, mut db) = history_fixture();
        let version = db.history_version.clone();
        fs::create_dir(paths.data.join("history.json")).unwrap();
        assert!(db.delete_history(&paths, None).is_err());
        assert_eq!(db.history_version, version);
        assert_eq!(db.history.len(), 52);
        for item in db.history {
            assert_eq!(fs::read(paths.outputs.join(item.file)).unwrap(), b"test");
        }
    }

    #[cfg(unix)]
    #[test]
    fn clearing_history_does_not_follow_links() {
        let (_dir, paths, mut db) = history_fixture();
        let link = paths.outputs.join(&db.history[1].file);
        let target = paths.data.join("reference.wav");
        fs::write(&target, b"keep").unwrap();
        fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(db.delete_history(&paths, None).is_err());
        assert!(paths.outputs.join(&db.history[0].file).exists());
        assert_eq!(fs::read(link).unwrap(), b"keep");
    }

    #[test]
    fn reference_and_output_keys_are_filenames_not_paths() {
        assert!(wavname("参考音频-a1.wav"));
        for s in [
            "../clip.wav",
            "../子/clip.wav",
            "a%2fb.wav",
            "/tmp/sample.wav",
            r"C:\clips\sample.wav",
            ".warm.wav",
            "stream.wav:secret",
            "file.wav ",
        ] {
            assert!(!wavname(s), "{s}");
        }
        assert!(!identifier("a'b"));
    }
    #[test]
    fn atomic_json_preserves_unicode_and_rejects_corrupt_content() {
        let dir = tempfile::tempdir().unwrap();
        save(dir.path(), "voices.json", &vec!["你好"]).unwrap();
        save(dir.path(), "voices.json", &vec!["再次保存"]).unwrap();
        let p = dir.path().join("voices.json");
        assert_eq!(read(&p, Vec::<String>::new()).unwrap(), vec!["再次保存"]);
        fs::write(&p, b"not json").unwrap();
        assert!(read(&p, Vec::<String>::new()).is_err());
        assert_eq!(fs::read(&p).unwrap(), b"not json");
    }
    #[test]
    fn finite_voice_parameter_ranges() {
        let mut v: Voice = serde_json::from_value(
            serde_json::json!({"name":"演示","engine":"cosyvoice","id":"a"}),
        )
        .unwrap();
        assert!(v.validate().is_ok());
        v.speed = f64::NAN;
        assert!(v.validate().is_err());
        v.speed = 1.;
        v.temperature = 100.;
        assert!(v.validate().is_err());
    }
}
