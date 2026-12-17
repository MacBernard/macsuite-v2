//! Scan ID stage A (Benedict, Dec 17 2026): the scanner-device source.
//! Windows WIA through PowerShell: WIA ships with Windows and every
//! TWAIN-class consumer scanner exposes a WIA interface, so no bundled
//! driver is needed. The helper scripts enumerate scanners and capture one
//! page as JPEG; a hung driver is killed on a deadline so the desk never
//! waits on a frozen device.

use serde_json::{json, Value};

#[cfg(target_os = "windows")]
mod wia {
    use std::path::PathBuf;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    pub const LIST_SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
try {
  $dm = New-Object -ComObject WIA.DeviceManager
  if ($dm.DeviceInfos.Count -eq 0) { Write-Output 'NOSCAN'; exit }
  for ($i = 1; $i -le $dm.DeviceInfos.Count; $i++) {
    $d = $dm.DeviceInfos.Item($i)
    $name = ''
    foreach ($pn in @('Name', 'Description')) {
      try { $v = $d.Properties.Item($pn).Value; if ($v) { $name = "$v"; break } } catch {}
    }
    if (-not $name) { try { $name = "$($d.Type)" } catch { $name = "Scanner $i" } }
    Write-Output ("{0}|{1}" -f $i, ($name -replace '\|', ' '))
  }
} catch { Write-Output ('ERR|' + $_.Exception.Message) }
"#;

    pub const CAPTURE_SCRIPT: &str = r#"
param([string]$Out, [int]$Idx = 1)
$ErrorActionPreference = 'Stop'
try {
  $dm = New-Object -ComObject WIA.DeviceManager
  if ($dm.DeviceInfos.Count -eq 0) { Write-Output 'NOSCAN'; exit }
  if ($Idx -lt 1 -or $Idx -gt $dm.DeviceInfos.Count) { $Idx = 1 }
  $dev = $dm.DeviceInfos.Item($Idx).Connect()
  $item = $dev.Items.Item(1)
  # wiaFormatJPEG
  $img = $item.Transfer('{B96B3CB1-0728-11D3-9D7F-0050562222EE}')
  $img.SaveFile($Out)
  Write-Output 'OK'
} catch { Write-Output ('ERR|' + $_.Exception.Message) }
"#;

    /// Runs a PowerShell helper to completion with a hard deadline: a stuck
    /// scanner driver must never hang the desk. The output is stdout only;
    /// stderr is drained but ignored unless the process fails to start.
    pub fn run_ps(script: &str, args: &[String], timeout: Duration) -> Result<String, String> {
        let mut path: PathBuf = std::env::temp_dir();
        path.push(format!("macsuite_scan_id_{}.ps1", std::process::id()));
        std::fs::write(&path, script).map_err(|e| format!("the scan helper could not be written: {}", e))?;
        let child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
            .arg(&path)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(c) => c,
            Err(e) => {
                let _ = std::fs::remove_file(&path);
                return Err(format!("the scan helper could not start: {}", e));
            }
        };
        let deadline = Instant::now() + timeout;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if Instant::now() > deadline {
                        let _ = child.kill();
                        let _ = std::fs::remove_file(&path);
                        return Err("the scanner did not respond in time; use the camera or a file instead".into());
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&path);
                    return Err(format!("the scan helper failed: {}", e));
                }
            }
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&path);
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    }
}

#[cfg(target_os = "windows")]
fn scan_list_impl() -> Result<Value, String> {
    let text = wia::run_ps(wia::LIST_SCRIPT, &[], std::time::Duration::from_secs(20))?;
    let mut devices = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.eq_ignore_ascii_case("NOSCAN") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("ERR|") {
            return Err(format!("the scanner list failed: {}", rest));
        }
        if let Some((idx, name)) = line.split_once('|') {
            if let Ok(i) = idx.trim().parse::<i64>() {
                devices.push(json!({ "index": i, "name": name.trim() }));
            }
        }
    }
    Ok(json!({ "devices": devices }))
}

#[cfg(not(target_os = "windows"))]
fn scan_list_impl() -> Result<Value, String> {
    Err("Scanner capture runs on Windows".into())
}

#[cfg(target_os = "windows")]
fn scan_capture_impl(device_index: i64) -> Result<Value, String> {
    use base64::Engine;
    let out = std::env::temp_dir().join(format!("macsuite_scan_id_{}.jpg", std::process::id()));
    let out_str = out.to_string_lossy().to_string();
    let _ = std::fs::remove_file(&out);
    let idx = if device_index < 1 { 1i64 } else { device_index };
    let text = wia::run_ps(
        wia::CAPTURE_SCRIPT,
        &[out_str.clone(), idx.to_string()],
        std::time::Duration::from_secs(90),
    )?;
    let text = text.trim().to_string();
    if text.eq_ignore_ascii_case("NOSCAN") {
        return Err("No scanner was found. Connect the scanner and try again.".into());
    }
    if let Some(rest) = text.strip_prefix("ERR|") {
        return Err(format!("the scanner refused the scan: {}", rest));
    }
    if !text.contains("OK") {
        return Err("the scanner did not return a scan".into());
    }
    let bytes = std::fs::read(&out).map_err(|e| format!("the scan could not be read: {}", e))?;
    let _ = std::fs::remove_file(&out);
    if bytes.is_empty() {
        return Err("the scanner returned an empty scan".into());
    }
    Ok(json!({ "mime": "image/jpeg", "b64": base64::engine::general_purpose::STANDARD.encode(bytes) }))
}

#[cfg(not(target_os = "windows"))]
fn scan_capture_impl(_device_index: i64) -> Result<Value, String> {
    Err("Scanner capture runs on Windows".into())
}

#[tauri::command]
pub fn scan_id_scanner_list() -> Result<Value, String> {
    scan_list_impl()
}

#[tauri::command]
pub fn scan_id_scanner_capture(device_index: i64) -> Result<Value, String> {
    scan_capture_impl(device_index)
}
