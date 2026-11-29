//! Read-only Linux resource observations. No backend commands or network calls.
use std::{fs, io::Read, path::Path, time::Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub used: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuMemory {
    pub card: String,
    pub vram: Memory,
}

#[derive(Debug)]
pub struct Sample {
    pub throughput: Option<Throughput>,
    pub observed: Instant,
    pub ram: Option<Memory>,
    pub server_rss: Option<u64>,
    pub owned_pid: Option<u32>,
    pub gpus: Vec<GpuMemory>,
}

#[derive(Debug)]
pub struct Throughput {
    pub prompt: f64,
    pub generation: f64,
}

impl Throughput {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let gauge = |name| {
            text.lines().find_map(|line| {
                let mut fields = line.split_whitespace();
                if fields.next()? != name {
                    return None;
                }
                fields
                    .next()?
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n > 0.0)
            })
        };
        Some(Self {
            prompt: gauge("llamacpp:prompt_tokens_seconds")?,
            generation: gauge("llamacpp:predicted_tokens_seconds")?,
        })
    }
}

fn bounded(path: &Path, limit: u64) -> Option<String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > limit {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn kb(text: &str, key: &str) -> Option<u64> {
    let value = text.lines().find_map(|line| line.strip_prefix(key))?;
    let mut parts = value.split_whitespace();
    let number = parts.next()?.parse::<u64>().ok()?;
    if parts.next()? != "kB" {
        return None;
    }
    number.checked_mul(1024)
}

pub fn memory(text: &str) -> Option<Memory> {
    let total = kb(text, "MemTotal:")?;
    let available = kb(text, "MemAvailable:")?;
    (total > 0 && available <= total).then(|| Memory {
        total,
        used: total - available,
    })
}

fn vram(total: &str, used: &str) -> Option<Memory> {
    let total = total.trim().parse::<u64>().ok()?;
    let used = used.trim().parse::<u64>().ok()?;
    (total > 0 && used <= total).then_some(Memory { total, used })
}

fn card_name(name: &str) -> bool {
    name.strip_prefix("card")
        .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
}

fn gpu_memory(root: &Path) -> Vec<GpuMemory> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut cards = Vec::new();
    for entry in entries.take(128).flatten() {
        let Some(card) = entry
            .file_name()
            .to_str()
            .filter(|n| card_name(n))
            .map(str::to_owned)
        else {
            continue;
        };
        let device = entry.path().join("device");
        if bounded(&device.join("vendor"), 32)
            .as_deref()
            .map(str::trim)
            != Some("0x1002")
        {
            continue;
        }
        let (Some(total), Some(used)) = (
            bounded(&device.join("mem_info_vram_total"), 64),
            bounded(&device.join("mem_info_vram_used"), 64),
        ) else {
            continue;
        };
        if let Some(vram) = vram(&total, &used) {
            cards.push(GpuMemory { card, vram });
        }
    }
    cards.sort_by(|a, b| a.card.cmp(&b.card));
    cards
}

pub fn sample(owned_pid: Option<u32>) -> Sample {
    Sample {
        throughput: None,
        observed: Instant::now(),
        ram: bounded(Path::new("/proc/meminfo"), 65536)
            .as_deref()
            .and_then(memory),
        server_rss: owned_pid.and_then(|pid| {
            bounded(
                &Path::new("/proc").join(pid.to_string()).join("status"),
                65536,
            )
            .as_deref()
            .and_then(|text| kb(text, "VmRSS:"))
        }),
        owned_pid,
        gpus: gpu_memory(Path::new("/sys/class/drm")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throughput_requires_reported_finite_positive_gauges() {
        let prompt = "llamacpp:prompt_tokens_seconds 120";
        let generation = "llamacpp:predicted_tokens_seconds";
        let parsed = Throughput::parse(&format!("{prompt}\n{generation} 31.5")).unwrap();
        assert_eq!(parsed.prompt, 120.0);
        assert_eq!(parsed.generation, 31.5);
        for value in ["0", "NaN", "inf", "-1"] {
            assert!(Throughput::parse(&format!("{prompt}\n{generation} {value}")).is_none());
        }
        assert!(Throughput::parse(prompt).is_none());
    }

    #[test]
    fn memory_uses_available_not_free_and_rejects_invalid_readings() {
        assert_eq!(
            memory("MemTotal: 100 kB\nMemFree: 1 kB\nMemAvailable: 40 kB\n"),
            Some(Memory {
                total: 102400,
                used: 61440
            })
        );
        assert_eq!(memory("MemTotal: 2 kB\nMemAvailable: 3 kB"), None);
        assert_eq!(memory("MemTotal: 10 kB\nMemFree: 2 kB"), None);
        assert_eq!(kb("VmRSS: 4 kB", "VmRSS:"), Some(4096));
        assert_eq!(vram("100", "101"), None);
        assert_eq!(
            vram("100", "42"),
            Some(Memory {
                total: 100,
                used: 42
            })
        );
        assert!(card_name("card12"));
        assert!(!card_name("card0-HDMI-A-1"));
    }
}
