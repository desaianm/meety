use anyhow::{bail, Result};
use std::fs;
pub const NANO_FILE: &str = "cohere-transcribe-2.0-nano-Q8_0.gguf";
pub const NANO_SIZE: u64 = 527_797_280;
pub const NANO_SHA256: &str = "2afb16bce03e75f2c25aefc3dbc0eaba8734a98a6ddb3bba50147d6b6fcbcd89";

pub fn verify_nano(file: &std::path::Path) -> Result<()> {
    use sha2::{Digest, Sha256};
    let mut input = fs::File::open(file)?;
    let mut hash = Sha256::new();
    let size = std::io::copy(&mut input, &mut hash)?;
    if size != NANO_SIZE || format!("{:x}", hash.finalize()) != NANO_SHA256 {
        bail!("Nano weights failed verification. Run meetlocal model install nano");
    }
    Ok(())
}
