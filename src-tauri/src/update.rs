//! Self-update for the portable RiLight folder.
//!
//! 1. Ask GitHub for the latest *published* release of RiMoo99/RiLight.
//! 2. If it is newer, download `update.json` and `RiLight.exe`, check size and SHA-256,
//!    and save them next to the running exe as `RiLight.new.exe` + `update-ready.json`.
//! 3. "Khởi động lại ngay" (or the next launch) renames the running exe to `RiLight.old.exe`,
//!    moves the new one into place and starts it. Windows allows renaming a running exe.
use sha2::{Digest, Sha256};
use std::{
    cmp::Ordering,
    fs,
    io::Read,
    path::PathBuf,
    time::Duration,
};

pub const REPO: &str = "RiMoo99/RiLight";
pub const API: &str = "https://api.github.com";

/// What the updater is doing; sent to the page as JSON.
/// `state`: idle | checking | latest | none | ready | error
#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Status {
    pub state: String,
    pub version: String,
    pub notes: String,
    pub message: String,
}

impl Status {
    fn new(state: &str, version: &str, notes: &str, message: &str) -> Self {
        Status { state: state.into(), version: version.into(), notes: notes.into(), message: message.into() }
    }
}

/// Files next to the running exe.
pub struct Paths {
    pub exe: PathBuf,
    pub new: PathBuf,
    pub old: PathBuf,
    pub marker: PathBuf,
}

impl Paths {
    pub fn current() -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        Some(Self::beside(exe))
    }
    pub fn beside(exe: PathBuf) -> Self {
        let dir = exe.parent().map(|d| d.to_path_buf()).unwrap_or_default();
        Paths { new: dir.join("RiLight.new.exe"), old: dir.join("RiLight.old.exe"), marker: dir.join("update-ready.json"), exe }
    }
}

#[derive(Clone, Debug, serde::Deserialize, serde::Serialize)]
pub struct Manifest {
    pub version: String,
    pub sha256: String,
    pub size: u64,
}

/// Compares "1.2.3" style versions (a leading "v" is ignored).
pub fn cmp_ver(a: &str, b: &str) -> Ordering {
    let parse = |s: &str| -> Vec<u64> { s.trim().trim_start_matches('v').split('.').map(|x| x.trim().parse::<u64>().unwrap_or(0)).collect() };
    let (x, y) = (parse(a), parse(b));
    for i in 0..3 {
        let (u, v) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if u != v {
            return u.cmp(&v);
        }
    }
    Ordering::Equal
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{:02x}", b)).collect()
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(120))
        .user_agent("RiLight-updater")
        .build()
}

/// A downloaded update that is complete and matches its checksum.
pub fn ready_manifest(p: &Paths) -> Option<Manifest> {
    let m: Manifest = serde_json::from_slice(&fs::read(&p.marker).ok()?).ok()?;
    let bytes = fs::read(&p.new).ok()?;
    (bytes.len() as u64 == m.size && sha256_hex(&bytes) == m.sha256.to_ascii_lowercase()).then_some(m)
}

/// Checks for a newer published release and downloads it. Never panics; errors come back as a status.
pub fn check(current: &str, api_base: &str, p: &Paths) -> Status {
    match check_inner(current, api_base, p) {
        Ok(s) => s,
        Err(e) => Status::new("error", "", "", &e),
    }
}

fn check_inner(current: &str, api_base: &str, p: &Paths) -> Result<Status, String> {
    let a = agent();
    let url = format!("{}/repos/{}/releases/latest", api_base.trim_end_matches('/'), REPO);
    let rel: serde_json::Value = match a.get(&url).set("Accept", "application/vnd.github+json").call() {
        Ok(r) => r.into_json().map_err(|e| format!("Phản hồi cập nhật không đọc được ({e})"))?,
        Err(ureq::Error::Status(404, _)) => return Ok(Status::new("none", current, "", "Chưa có bản phát hành nào.")),
        Err(e) => return Err(format!("Không kết nối được máy chủ cập nhật ({e})")),
    };
    let tag = rel["tag_name"].as_str().unwrap_or("").trim().trim_start_matches('v').to_string();
    let notes = rel["body"].as_str().unwrap_or("").to_string();
    if tag.is_empty() || cmp_ver(&tag, current) != Ordering::Greater {
        return Ok(Status::new("latest", current, "", ""));
    }
    if let Some(m) = ready_manifest(p) {
        if m.version == tag {
            return Ok(Status::new("ready", &tag, &notes, ""));
        }
    }
    let asset = |name: &str| -> Option<String> {
        rel["assets"].as_array()?.iter().find(|x| x["name"].as_str() == Some(name))?["browser_download_url"].as_str().map(String::from)
    };
    let manifest_url = asset("update.json").ok_or("Bản phát hành thiếu update.json")?;
    let exe_url = asset("RiLight.exe").ok_or("Bản phát hành thiếu RiLight.exe")?;
    let m: Manifest = a
        .get(&manifest_url)
        .call()
        .map_err(|e| format!("Không tải được update.json ({e})"))?
        .into_json()
        .map_err(|e| format!("update.json không đọc được ({e})"))?;
    if m.version != tag {
        return Err(format!("update.json ({}) khác số phiên bản phát hành ({tag})", m.version));
    }
    let mut bytes = Vec::with_capacity(m.size as usize);
    a.get(&exe_url)
        .call()
        .map_err(|e| format!("Không tải được RiLight.exe ({e})"))?
        .into_reader()
        .take(m.size + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Tải RiLight.exe bị ngắt ({e})"))?;
    if bytes.len() as u64 != m.size || sha256_hex(&bytes) != m.sha256.to_ascii_lowercase() {
        return Err("Tệp tải về bị hỏng (sai mã kiểm tra). Lần sau mở app sẽ thử lại.".into());
    }
    fs::write(&p.new, &bytes).map_err(|e| format!("Không ghi được vào thư mục của RiLight ({e})"))?;
    fs::write(&p.marker, serde_json::to_vec(&m).unwrap_or_default()).map_err(|e| format!("Không ghi được update-ready.json ({e})"))?;
    Ok(Status::new("ready", &tag, &notes, ""))
}

/// Moves the downloaded exe into place and starts it; the caller must exit right after.
/// The new process waits for this one to end before it starts (see `--wait-pid` in main).
pub fn swap_and_spawn(p: &Paths, args: &[String]) -> Result<(), String> {
    ready_manifest(p).ok_or("Không có bản cập nhật hợp lệ.")?;
    let _ = fs::remove_file(&p.old);
    fs::rename(&p.exe, &p.old).map_err(|e| format!("Không đổi tên được RiLight.exe ({e})"))?;
    if let Err(e) = fs::rename(&p.new, &p.exe) {
        let _ = fs::rename(&p.old, &p.exe);
        return Err(format!("Không đặt được bản mới vào chỗ ({e})"));
    }
    let _ = fs::remove_file(&p.marker);
    std::process::Command::new(&p.exe)
        .arg(format!("--wait-pid={}", std::process::id()))
        .args(args)
        .spawn()
        .map_err(|e| format!("Không mở được bản mới ({e})"))?;
    Ok(())
}

/// Removes what a finished update leaves behind.
pub fn cleanup(p: &Paths) {
    let _ = fs::remove_file(&p.old);
    if !p.new.exists() {
        let _ = fs::remove_file(&p.marker);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert_eq!(cmp_ver("1.2.0", "1.1.9"), Ordering::Greater);
        assert_eq!(cmp_ver("v1.10.0", "1.9.9"), Ordering::Greater);
        assert_eq!(cmp_ver("1.1", "1.1.0"), Ordering::Equal);
        assert_eq!(cmp_ver("1.1.0", "1.1.1"), Ordering::Less);
    }
}
