//! One bounded JSON line per connection. Authenticated local AF_UNIX on Windows/Linux.
use crate::{desktop, service::AppService};
use serde::Deserialize;
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    token: String,
    command: String,
    #[serde(default)]
    request: Value,
}
pub fn start(
    handle: tauri::AppHandle,
    service: Arc<AppService>,
    directory: &Path,
) -> std::io::Result<()> {
    let path = directory.join("quietkey.sock");
    // The vault process lock is held before this function, so no live owner is removed.
    if path.exists() {
        std::fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    }
    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    crate::preferences::write_atomic(
        directory,
        "socket.json",
        serde_json::to_vec(&json!({"transport":"unix", "path":path, "token":token, "protocol":1}))
            .unwrap()
            .as_slice(),
    )
    .map_err(|_| std::io::Error::other("Could not write local endpoint"))?;
    let active = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            if active.fetch_add(1, Ordering::SeqCst) >= 8 {
                active.fetch_sub(1, Ordering::SeqCst);
                continue;
            }
            let (handle, service, token, active) = (
                handle.clone(),
                service.clone(),
                token.clone(),
                active.clone(),
            );
            std::thread::spawn(move || {
                let _ = serve(stream, &token, &handle, &service);
                active.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    Ok(())
}
pub fn cleanup(directory: &Path) {
    let _ = std::fs::remove_file(directory.join("socket.json"));
    let _ = std::fs::remove_file(directory.join("quietkey.sock"));
}
fn serve(
    mut stream: UnixStream,
    token: &str,
    handle: &tauri::AppHandle,
    service: &AppService,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    use std::io::Read;
    BufReader::new(&mut stream)
        .take(1_048_577)
        .read_until(b'\n', &mut bytes)?;
    let response = if bytes.len() > 1_048_576 || bytes.last() != Some(&b'\n') {
        json!({"ok":false,"error":{"code":"PROTOCOL","message":"Expected one JSON line, at most 1 MiB"}})
    } else {
        match serde_json::from_slice::<Request>(&bytes) {
            Ok(mut request) if equal_token(&request.token, token) => {
                use zeroize::Zeroize;
                request.token.zeroize();
                match desktop::dispatch(handle, service, &request.command, request.request) {
                    Ok(result) => json!({"ok":true,"result":result}),
                    Err(error) => json!({"ok":false,"error":error}),
                }
            }
            _ => {
                json!({"ok":false,"error":{"code":"UNAUTHORIZED","message":"Invalid local request or token"}})
            }
        }
    };
    let mut output = zeroize::Zeroizing::new(serde_json::to_vec(&response)?);
    output.push(b'\n');
    stream.write_all(&output)
}
fn equal_token(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}
