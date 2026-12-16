use crate::config::Output;
use serde::Serialize;
use tokio::process::Command;

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Levels {
    pub volume: u8,
    pub muted: bool,
    pub mic_muted: bool,
    pub output: Option<Output>,
}

pub async fn levels(outputs: &[Output]) -> Option<Levels> {
    let (sink, source, active) = tokio::join!(read("@DEFAULT_AUDIO_SINK@"), read("@DEFAULT_AUDIO_SOURCE@"), active_output(outputs));
    let ((volume, muted), (_, mic_muted)) = (sink?, source?);
    Some(Levels { volume, muted, mic_muted, output: active.map(|index| outputs[index].clone()) })
}

pub async fn next_output(outputs: &[Output]) -> bool {
    let next = next_index(active_output(outputs).await, outputs.len());
    let Some(output) = outputs.get(next) else { return false };
    succeeds("pactl", &["set-default-sink", &output.sink]).await
}

pub async fn set_volume(level: u8) -> bool {
    let level = format!("{level}%");
    succeeds("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &level]).await && succeeds("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "0"]).await
}

async fn active_output(outputs: &[Output]) -> Option<usize> {
    if outputs.is_empty() {
        return None;
    }
    let reply = Command::new("pactl").arg("get-default-sink").output().await.ok()?;
    let sink = String::from_utf8_lossy(&reply.stdout);
    outputs.iter().position(|output| output.sink == sink.trim())
}

fn next_index(current: Option<usize>, count: usize) -> usize {
    current.map_or(0, |index| (index + 1) % count)
}

async fn succeeds(program: &str, args: &[&str]) -> bool {
    Command::new(program).args(args).status().await.is_ok_and(|status| status.success())
}

async fn read(target: &str) -> Option<(u8, bool)> {
    let output = Command::new("wpctl").args(["get-volume", target]).output().await.ok()?;
    parse(&String::from_utf8_lossy(&output.stdout))
}

fn parse(line: &str) -> Option<(u8, bool)> {
    let level: f32 = line.strip_prefix("Volume: ")?.split_whitespace().next()?.parse().ok()?;
    Some(((level * 100.0).round().clamp(0.0, 255.0) as u8, line.contains("[MUTED]")))
}

#[cfg(test)]
mod tests {
    use super::{next_index, parse};

    #[test]
    fn reads_volume_and_mute() {
        assert_eq!(parse("Volume: 0.45\n"), Some((45, false)));
        assert_eq!(parse("Volume: 1.00 [MUTED]\n"), Some((100, true)));
        assert_eq!(parse(""), None);
    }

    #[test]
    fn next_output_wraps_and_starts_at_the_first() {
        assert_eq!(next_index(Some(0), 2), 1);
        assert_eq!(next_index(Some(1), 2), 0);
        assert_eq!(next_index(None, 2), 0);
    }
}
