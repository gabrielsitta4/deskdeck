use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

fn socket() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let instance = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
    Some(PathBuf::from(runtime).join("hypr").join(instance).join(".socket.sock"))
}

async fn ask(request: &str) -> Option<String> {
    let mut stream = UnixStream::connect(socket()?).await.ok()?;
    stream.write_all(request.as_bytes()).await.ok()?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.ok()?;
    Some(reply)
}

pub async fn focused_pid() -> Option<u32> {
    let reply = ask("j/activewindow").await?;
    let window: serde_json::Value = serde_json::from_str(&reply).ok()?;
    window["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok())
}

pub async fn focus(pid: u32) -> bool {
    ask(&format!("dispatch focuswindow pid:{pid}")).await.is_some_and(|reply| reply.trim() == "ok")
}
