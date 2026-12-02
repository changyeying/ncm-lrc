use anyhow::{anyhow, Result};
use regex::Regex;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NeteaseResource {
    Song(u64),
    Album(u64),
}

fn resource_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[/#?&])(song|album)(?:\?(?:[^#\s]*&)?id=|/)(\d+)").unwrap()
    })
}

pub fn looks_like_url(input: &str) -> bool {
    let s = input.trim().to_lowercase();
    s.starts_with("http://")
        || s.starts_with("https://")
        || s.starts_with("music.163.com")
        || s.starts_with("y.music.163.com")
        || s.starts_with("163cn.tv")
}

pub fn parse_netease_url(input: &str) -> Result<NeteaseResource> {
    let trimmed = input.trim();
    let Some(caps) = resource_re().captures(trimmed) else {
        return Err(anyhow!(
            "无法从链接中识别单曲或专辑 ID（仅支持网易云单曲 song 或专辑 album 链接）: {trimmed}"
        ));
    };
    let kind = caps[1].to_lowercase();
    let id: u64 = caps[2]
        .parse()
        .map_err(|_| anyhow!("无效的网易云资源 ID: {}", &caps[2]))?;
    match kind.as_str() {
        "song" => Ok(NeteaseResource::Song(id)),
        "album" => Ok(NeteaseResource::Album(id)),
        _ => Err(anyhow!("不支持的资源类型: {kind}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_song_urls() {
        assert_eq!(
            parse_netease_url("https://music.163.com/#/song?id=186016").unwrap(),
            NeteaseResource::Song(186016)
        );
        assert_eq!(
            parse_netease_url("https://music.163.com/song?id=186016").unwrap(),
            NeteaseResource::Song(186016)
        );
        assert_eq!(
            parse_netease_url("https://y.music.163.com/m/song?userid=123&id=186016&uct2=abc")
                .unwrap(),
            NeteaseResource::Song(186016)
        );
        assert_eq!(
            parse_netease_url("https://music.163.com/song/186016").unwrap(),
            NeteaseResource::Song(186016)
        );
    }

    #[test]
    fn test_parse_album_urls() {
        assert_eq!(
            parse_netease_url("https://music.163.com/#/album?id=34209").unwrap(),
            NeteaseResource::Album(34209)
        );
        assert_eq!(
            parse_netease_url("https://y.music.163.com/m/album?id=34209").unwrap(),
            NeteaseResource::Album(34209)
        );
        assert_eq!(
            parse_netease_url("https://music.163.com/album/34209").unwrap(),
            NeteaseResource::Album(34209)
        );
    }

    #[test]
    fn test_reject_unsupported_url() {
        assert!(parse_netease_url("https://music.163.com/#/playlist?id=12345").is_err());
        assert!(parse_netease_url("https://example.com/foo").is_err());
    }

    #[test]
    fn test_looks_like_url() {
        assert!(looks_like_url("https://music.163.com/#/song?id=1"));
        assert!(looks_like_url("http://163cn.tv/abc"));
        assert!(!looks_like_url("./Music/Album"));
        assert!(!looks_like_url("."));
    }
}
