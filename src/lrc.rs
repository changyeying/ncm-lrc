use crate::models::LyricPayload;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::OnceLock;

fn ts_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[(\d{2,3}):(\d{2})(?:\.(\d{1,3}))?\]").unwrap())
}

fn meta_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)^\[(ti|ar|al|by|offset):.*\]$").unwrap())
}

fn to_ms(mins: &str, secs: &str, frac: Option<&str>) -> u64 {
    let m: u64 = mins.parse().unwrap_or(0);
    let s: u64 = secs.parse().unwrap_or(0);
    let ms: u64 = match frac {
        Some(f) if !f.is_empty() => {
            let mut padded = f.to_string();
            while padded.len() < 3 {
                padded.push('0');
            }
            padded[..3].parse().unwrap_or(0)
        }
        _ => 0,
    };
    (m * 60 + s) * 1000 + ms
}

pub type LrcTimeline = BTreeMap<u64, (String, Vec<String>)>;

pub fn parse_lrc_lines(raw: &str) -> (Vec<String>, LrcTimeline) {
    let mut headers = Vec::new();
    let mut timeline: LrcTimeline = BTreeMap::new();

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let matches: Vec<_> = ts_re().find_iter(line).collect();
        if matches.is_empty() {
            if meta_re().is_match(line) {
                headers.push(line.to_string());
            }
            continue;
        }
        let text = ts_re().replace_all(line, "").trim().to_string();
        if text.is_empty() {
            continue;
        }
        for m in matches {
            let ts_str = m.as_str().to_string();
            if let Some(caps) = ts_re().captures(&ts_str) {
                let ms = to_ms(&caps[1], &caps[2], caps.get(3).map(|x| x.as_str()));
                timeline
                    .entry(ms)
                    .or_insert_with(|| (ts_str, Vec::new()))
                    .1
                    .push(text.clone());
            }
        }
    }
    (headers, timeline)
}

pub fn merge_bilingual_lrc(orig_lrc: &str, trans_lrc: &str, include_headers: bool) -> String {
    let (headers, orig_map) = parse_lrc_lines(orig_lrc);
    let (_, trans_map) = parse_lrc_lines(trans_lrc);

    let mut output = Vec::new();
    if include_headers {
        output.extend(headers);
    }

    for (ts_ms, (ts_str, orig_lines)) in &orig_map {
        for line in orig_lines {
            output.push(format!("{}{}", ts_str, line));
        }
        if let Some((_, trans_lines)) = trans_map.get(ts_ms) {
            for t_line in trans_lines {
                output.push(format!("{}{}", ts_str, t_line));
            }
        }
    }

    if output.is_empty() {
        String::new()
    } else {
        format!("{}\n", output.join("\n"))
    }
}

pub fn is_instrumental_or_empty(payload: &LyricPayload) -> bool {
    if payload.nolyric || payload.uncollected {
        return true;
    }
    let orig = payload.orig_lyric.trim();
    if orig.is_empty() {
        return true;
    }
    let (_, orig_map) = parse_lrc_lines(orig);
    if orig_map.is_empty() {
        return true;
    }
    let all_lines: Vec<_> = orig_map.values().flat_map(|(_, v)| v.iter()).collect();
    all_lines.len() == 1 && all_lines[0].contains("纯音乐")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_merge_bilingual_parallel_lines() {
        let orig = "[00:12.34]原歌词内容\n[00:20.00]第二句";
        let trans = "[00:12.34]中文翻译内容";
        let merged = merge_bilingual_lrc(orig, trans, false);
        assert_eq!(
            merged,
            "[00:12.34]原歌词内容\n[00:12.34]中文翻译内容\n[00:20.00]第二句\n"
        );
    }

    #[test]
    fn test_merge_fallback_without_translation() {
        let merged = merge_bilingual_lrc("[00:05.00]Only original", "", false);
        assert_eq!(merged, "[00:05.00]Only original\n");
    }

    #[test]
    fn test_instrumental_detection() {
        assert!(is_instrumental_or_empty(&LyricPayload {
            nolyric: true,
            ..Default::default()
        }));
        assert!(is_instrumental_or_empty(&LyricPayload {
            orig_lyric: "[00:00.00]纯音乐，请欣赏".to_string(),
            ..Default::default()
        }));
        assert!(!is_instrumental_or_empty(&LyricPayload {
            orig_lyric: "[00:10.00]Hello".to_string(),
            ..Default::default()
        }));
    }
}
