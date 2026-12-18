use std::path::Path;
use std::process::Command;

pub fn download_and_extract(url: &str, zip: &Path, dest: &Path) -> bool {
    if cfg!(target_os = "windows") {
        let ps = format!(
            "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{}'; Expand-Archive -Path '{}' -DestinationPath '{}' -Force",
            url,
            zip.display(),
            zip.display(),
            dest.display()
        );
        Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    } else {
        let dl = Command::new("curl")
            .args(["-fL", "--retry", "2", "-o"])
            .arg(zip)
            .arg(url)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        dl && Command::new("unzip")
            .arg("-o")
            .arg(zip)
            .arg("-d")
            .arg(dest)
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}
