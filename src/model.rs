use crate::store::{atomic_write, Paths};
use anyhow::{bail, Context, Result};
use base64::Engine;
use clap::ValueEnum;
use moonshine_rs::ModelArch;
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::PathBuf, process::Command};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    #[default]
    Nano,
    Small,
    Medium,
}
impl Choice {
    pub fn name(self) -> &'static str {
        match self {
            Self::Nano => "nano",
            Self::Small => "small",
            Self::Medium => "medium",
        }
    }
    pub fn arch(self) -> Result<ModelArch> {
        Ok(match self {
            Self::Nano => bail!("Nano uses transcribe.cpp"),
            Self::Small => ModelArch::SmallStreaming,
            Self::Medium => ModelArch::MediumStreaming,
        })
    }
}
pub fn selected(p: &Paths) -> Choice {
    fs::read(p.root.join("model.json"))
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default()
}
pub fn select(p: &Paths, choice: Choice) -> Result<()> {
    atomic_write(&p.root.join("model.json"), &serde_json::to_vec(&choice)?)
}
pub fn path(p: &Paths, choice: Choice) -> PathBuf {
    if choice == Choice::Nano {
        return p.root.join("models/cohere-transcribe-2.0-nano");
    }
    p.root
        .join("models")
        .join(format!("moonshine-{}-streaming-en", choice.name()))
}
#[derive(Deserialize)]
struct Manifest {
    groups: Vec<Group>,
}
#[derive(Deserialize)]
struct Group {
    files: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    url: String,
    size: u64,
    #[serde(default)]
    checksum: Option<String>,
    #[serde(default)]
    checksum_type: String,
}
const NANO_FILE: &str = "cohere-transcribe-2.0-nano-Q8_0.gguf";
const NANO_SIZE: u64 = 527_797_280;
const NANO_URL: &str = "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf";
const NANO_SHA256: &str = "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89";

fn nano_weights(p: &Paths) -> PathBuf {
    path(p, Choice::Nano).join(NANO_FILE)
}

fn verify_nano(file: &std::path::Path) -> Result<()> {
    use sha2::{Digest, Sha256};
    let mut input = fs::File::open(file)?;
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut input, &mut hash)?;
    if size != NANO_SIZE || format!("{:x}", hash.finalize()) != NANO_SHA256 {
        bail!("Nano weights failed verification. Run meetlocal model install nano");
    }
    Ok(())
}

pub fn verified_nano(p: &Paths) -> Result<PathBuf> {
    let file = nano_weights(p);
    verify_nano(&file)?;
    Ok(file)
}

fn verify_asset(file: &std::path::Path, asset: &Asset) -> Result<()> {
    if asset.url == NANO_URL {
        return verify_nano(file);
    }
    if fs::metadata(file)?.len() != asset.size {
        bail!("Wrong model size for {}", asset.name);
    }
    if let Some(expected) = &asset.checksum {
        if asset.checksum_type != "crc32c" {
            bail!("Unsupported checksum type");
        }
        let mut input = fs::File::open(file)?;
        let mut checksum = 0;
        let mut buffer = [0; 65536];
        loop {
            let n = input.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            checksum = crc32c::crc32c_append(checksum, &buffer[..n]);
        }
        if expected != &base64::engine::general_purpose::STANDARD.encode(checksum.to_be_bytes()) {
            bail!("Checksum mismatch for {}", asset.name);
        }
    }
    Ok(())
}
pub fn ready(p: &Paths, choice: Choice) -> bool {
    path(p, choice).join("installed.json").is_file()
        && (choice != Choice::Nano
            || fs::metadata(nano_weights(p)).is_ok_and(|m| m.is_file() && m.len() == NANO_SIZE))
}

pub fn fallback(p: &Paths, choice: Choice) -> Option<Choice> {
    if choice != Choice::Nano {
        return None;
    }
    [Choice::Medium, Choice::Small]
        .into_iter()
        .find(|&m| ready(p, m))
}

pub fn available(p: &Paths, choice: Choice) -> bool {
    ready(p, choice) || fallback(p, choice).is_some()
}
pub fn install(p: &Paths, choice: Choice) -> Result<()> {
    use fs2::FileExt;
    let lock = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(p.root.join("models/install.lock"))?;
    lock.try_lock_exclusive()
        .context("A model download is already running")?;
    let directory = path(p, choice);
    fs::create_dir_all(&directory)?;
    let manifest: Manifest = serde_json::from_str(&dependencies(choice)?)?;
    for asset in manifest.groups.iter().flat_map(|g| &g.files) {
        if !(asset.url.starts_with("https://download.moonshine.ai/") || asset.url == NANO_URL)
            || asset.name.contains('/')
            || asset.name.contains('\\')
            || asset.name.starts_with('.')
        {
            bail!("Unexpected model manifest asset");
        }
        let destination = directory.join(&asset.name);
        if verify_asset(&destination, asset).is_ok() {
            continue;
        }
        let temp = destination.with_extension(format!("{}.download", uuid::Uuid::new_v4()));
        eprintln!(
            "Downloading {} ({} MB); no audio upload",
            asset.name,
            asset.size / 1_000_000
        );
        let result = (|| -> Result<()> {
            let status = Command::new("/usr/bin/curl")
                .args([
                    "--fail",
                    "--location",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--connect-timeout",
                    "20",
                    "--max-time",
                    "600",
                    "--retry",
                    "2",
                    "--output",
                ])
                .arg(&temp)
                .arg(&asset.url)
                .status()
                .context("Start model download")?;
            if !status.success() {
                bail!("Model download failed; retry when online");
            }
            verify_asset(&temp, asset)?;
            fs::rename(&temp, &destination)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result?;
    }
    atomic_write(
        &directory.join("installed.json"),
        b"{\"language\":\"en\",\"quantization\":\"int8\"}",
    )?;
    select(p, choice)?;
    Ok(())
}
pub fn dependencies(choice: Choice) -> Result<String> {
    if choice == Choice::Nano {
        return Ok(serde_json::json!({"groups":[{"files":[{
            "name": NANO_FILE, "url": NANO_URL, "size": NANO_SIZE,
            "checksum_type": "sha256", "checksum": NANO_SHA256
        }]}]})
        .to_string());
    }
    Ok(moonshine_rs::get_stt_dependencies(
        "en",
        Some(choice.arch()?),
        false,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nano_defaults_and_fallback_preserve_explicit_choices() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = Paths::new(Some(dir.path().into()))?;
        assert_eq!(selected(&p), Choice::Nano);
        assert!(!available(&p, Choice::Nano));
        for choice in [Choice::Small, Choice::Medium] {
            let dir = path(&p, choice);
            fs::create_dir_all(&dir)?;
            fs::write(dir.join("installed.json"), "{}")?;
            assert!(available(&p, Choice::Nano));
            assert_eq!(fallback(&p, Choice::Nano), Some(choice));
            assert_eq!(selected(&p), Choice::Nano);
        }
        select(&p, Choice::Small)?;
        assert_eq!(selected(&p), Choice::Small);
        assert_eq!(fallback(&p, Choice::Small), None);
        Ok(())
    }
}
