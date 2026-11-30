use regex::{Captures, Regex};
use std::sync::OnceLock;

pub const DEFAULT_TEMPLATE: &str = "$fillLength(${index},0,2). ${name}";

fn illegal_chars_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"[\\/:*?"<>|]+"#).unwrap())
}

fn fill_length_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\$fillLength\(([^,]+),([^,]*),(\d+)\)").unwrap())
}

pub fn sanitize_filename(name: &str) -> String {
    let cleaned = illegal_chars_re().replace_all(name, "_");
    let trimmed = cleaned.trim_matches(|c: char| c == ' ' || c == '.');
    if trimmed.is_empty() {
        "untitled".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn render_lrc_filename(
    index: u32,
    name: &str,
    singer: &str,
    album: &str,
    song_id: u64,
    template: &str,
    min_index_width: usize,
) -> String {
    let idx_str = index.to_string();
    let mut rendered = template
        .replace("${id}", &song_id.to_string())
        .replace("${index}", &idx_str)
        .replace("${name}", &sanitize_filename(name))
        .replace(
            "${singer}",
            &if singer.is_empty() {
                String::new()
            } else {
                sanitize_filename(singer)
            },
        )
        .replace(
            "${album}",
            &if album.is_empty() {
                String::new()
            } else {
                sanitize_filename(album)
            },
        );

    rendered = fill_length_re()
        .replace_all(&rendered, |caps: &Captures| {
            let content = caps[1].trim();
            let pad_char = caps[2].chars().next().unwrap_or('0');
            let req_width: usize = caps[3].parse().unwrap_or(0);
            let width = if content == idx_str {
                req_width.max(min_index_width)
            } else {
                req_width
            };
            let char_len = content.chars().count();
            if char_len >= width {
                content.to_string()
            } else {
                format!(
                    "{}{}",
                    pad_char.to_string().repeat(width - char_len),
                    content
                )
            }
        })
        .to_string();

    let mut final_name = sanitize_filename(&rendered);
    if !final_name.to_lowercase().ends_with(".lrc") {
        final_name.push_str(".lrc");
    }
    final_name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_naming() {
        let out = render_lrc_filename(3, "荊の城", "凋叶棕", "辿", 123, DEFAULT_TEMPLATE, 2);
        assert_eq!(out, "03. 荊の城.lrc");
    }

    #[test]
    fn test_illegal_chars_and_padding() {
        let out = render_lrc_filename(
            3,
            "Track: A/B*C?",
            "Artist",
            "Album",
            99,
            "$fillLength(${index},0,3) - ${name}",
            2,
        );
        assert_eq!(out, "003 - Track_ A_B_C_.lrc");
    }

    #[test]
    fn test_dynamic_min_width_for_large_albums() {
        let out = render_lrc_filename(5, "Intro", "", "", 1, DEFAULT_TEMPLATE, 3);
        assert_eq!(out, "005. Intro.lrc");
    }
}
