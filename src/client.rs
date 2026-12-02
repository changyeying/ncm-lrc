use crate::models::{LyricPayload, RemoteAlbum, RemoteTrack, SearchAlbumCandidate};
use anyhow::{anyhow, Context, Result};
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, COOKIE, REFERER, USER_AGENT};
use serde_json::Value;
use std::time::Duration;

pub trait NeteaseClient {
    fn search_albums(&self, keyword: &str, limit: usize) -> Result<Vec<SearchAlbumCandidate>>;
    fn get_album_detail(&self, album_id: u64) -> Result<RemoteAlbum>;
    fn get_song_detail(&self, song_id: u64) -> Result<RemoteTrack>;
    fn get_lyric(&self, song_id: u64) -> Result<LyricPayload>;
}

pub struct ReqwestNeteaseClient {
    http: Client,
    api_base: String,
    delay_ms: u64,
}

impl ReqwestNeteaseClient {
    pub fn new(cookie: Option<&str>, delay_ms: u64) -> Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36",
            ),
        );
        headers.insert(REFERER, HeaderValue::from_static("https://music.163.com/"));
        if let Some(c) = cookie.map(str::trim).filter(|s| !s.is_empty()) {
            let val = HeaderValue::from_str(c).context("Invalid Cookie header value")?;
            headers.insert(COOKIE, val);
        }
        let http = Client::builder()
            .default_headers(headers)
            .timeout(Duration::from_secs(15))
            .build()?;
        Ok(Self {
            http,
            api_base: "https://music.163.com/api".to_string(),
            delay_ms,
        })
    }

    fn polite_delay(&self) {
        if self.delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(self.delay_ms));
        }
    }
}

impl NeteaseClient for ReqwestNeteaseClient {
    fn search_albums(&self, keyword: &str, limit: usize) -> Result<Vec<SearchAlbumCandidate>> {
        self.polite_delay();
        // /search/get/web 返回加密字符串，改用 cloudsearch/pc 获取明文 JSON
        let url = format!("{}/cloudsearch/pc", self.api_base);
        let resp: Value = self
            .http
            .post(&url)
            .form(&[
                ("s", keyword),
                ("type", "10"),
                ("offset", "0"),
                ("limit", &limit.to_string()),
            ])
            .send()?
            .error_for_status()?
            .json()?;

        let albums = resp
            .pointer("/result/albums")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let mut out = Vec::with_capacity(albums.len());
        for a in albums {
            let Some(album_id) = a.get("id").and_then(|v| v.as_u64()) else {
                continue;
            };
            let name = a
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let artist_name = a
                .pointer("/artist/name")
                .and_then(|v| v.as_str())
                .or_else(|| {
                    a.get("artists")
                        .and_then(|v| v.as_array())
                        .and_then(|arr| arr.first())
                        .and_then(|x| x.get("name"))
                        .and_then(|v| v.as_str())
                })
                .unwrap_or("")
                .to_string();
            let size = a.get("size").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            out.push(SearchAlbumCandidate {
                album_id,
                name,
                artist_name,
                size,
            });
        }
        Ok(out)
    }

    fn get_album_detail(&self, album_id: u64) -> Result<RemoteAlbum> {
        self.polite_delay();
        let url = format!("{}/v1/album/{}", self.api_base, album_id);
        let resp: Value = self.http.get(&url).send()?.error_for_status()?.json()?;

        let album_name = resp
            .pointer("/album/name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let artists = resp
            .pointer("/album/artists")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        let songs = resp
            .get("songs")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let mut tracks = Vec::with_capacity(songs.len());
        for (idx, s) in songs.iter().enumerate() {
            let Some(song_id) = s.get("id").and_then(|v| v.as_u64()) else {
                continue;
            };
            let name = s
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let disc_no = match s.get("cd") {
                Some(Value::String(st)) => st.trim().parse::<u32>().unwrap_or(1),
                Some(Value::Number(n)) => n.as_u64().unwrap_or(1) as u32,
                _ => 1,
            };
            let track_no = s
                .get("no")
                .and_then(|v| v.as_u64())
                .map(|n| n as u32)
                .filter(|&n| n > 0)
                .unwrap_or((idx + 1) as u32);
            let song_artists = s
                .get("ar")
                .or_else(|| s.get("artists"))
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            tracks.push(RemoteTrack {
                song_id,
                name,
                artists: song_artists,
                album_name: album_name.clone(),
                track_no,
                disc_no,
            });
        }

        Ok(RemoteAlbum {
            album_id,
            name: album_name,
            artists,
            tracks,
        })
    }

    fn get_song_detail(&self, song_id: u64) -> Result<RemoteTrack> {
        self.polite_delay();
        let url = format!("{}/v1/song/detail", self.api_base);
        let resp: Value = self
            .http
            .get(&url)
            .query(&[("ids", format!("[{song_id}]"))])
            .send()?
            .error_for_status()?
            .json()?;

        let song = resp
            .get("songs")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .ok_or_else(|| anyhow!("未找到歌曲详情 (ID: {song_id})"))?;

        let name = song
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let artists = song
            .get("ar")
            .or_else(|| song.get("artists"))
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()).map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let album_name = song
            .pointer("/al/name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let disc_no = match song.get("cd") {
            Some(Value::String(st)) => st.trim().parse::<u32>().unwrap_or(1),
            Some(Value::Number(n)) => n.as_u64().unwrap_or(1) as u32,
            _ => 1,
        };
        let track_no = song
            .get("no")
            .and_then(|v| v.as_u64())
            .map(|n| n as u32)
            .filter(|&n| n > 0)
            .unwrap_or(1);

        Ok(RemoteTrack {
            song_id,
            name,
            artists,
            album_name,
            track_no,
            disc_no,
        })
    }

    fn get_lyric(&self, song_id: u64) -> Result<LyricPayload> {
        self.polite_delay();
        let url = format!("{}/song/lyric", self.api_base);
        let resp: Value = self
            .http
            .get(&url)
            .query(&[
                ("id", song_id.to_string()),
                ("lv", "-1".to_string()),
                ("tv", "-1".to_string()),
                ("kv", "-1".to_string()),
            ])
            .send()?
            .error_for_status()?
            .json()?;

        Ok(LyricPayload {
            orig_lyric: resp
                .pointer("/lrc/lyric")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            trans_lyric: resp
                .pointer("/tlyric/lyric")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            nolyric: resp
                .get("nolyric")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            uncollected: resp
                .get("uncollected")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
        })
    }
}
