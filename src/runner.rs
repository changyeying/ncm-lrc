use crate::client::NeteaseClient;
use crate::lrc::{is_instrumental_or_empty, merge_bilingual_lrc};
use crate::matcher::{align_disc_tracks, clean_album_query, select_best_album};
use crate::models::{ProcessRecord, ProcessStatus, RemoteTrack};
use crate::naming::render_lrc_filename;
use crate::scanner::scan_target;
use crate::url::NeteaseResource;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnExisting {
    Skip,
    Overwrite,
}

#[derive(Debug, Clone)]
pub struct RunOptions {
    pub on_existing: OnExisting,
    pub template: String,
    pub dry_run: bool,
    pub write_instrumental: bool,
}

pub fn run_pipeline(
    target: &Path,
    client: &dyn NeteaseClient,
    opts: &RunOptions,
) -> Vec<ProcessRecord> {
    let albums = scan_target(target);
    let mut records = Vec::new();

    if albums.is_empty() {
        println!(
            "[INFO] 未在 {} 发现可处理的专辑或音频目录。",
            target.display()
        );
        return records;
    }

    for album in &albums {
        let query = clean_album_query(&album.album_query_dir_name);
        println!(
            "\n[ALBUM] {} (检索: '{}')",
            album.album_dir.display(),
            query
        );

        let candidates = match client.search_albums(&query, 10) {
            Ok(c) => c,
            Err(e) => {
                println!("  [FAIL] 专辑搜索失败: {e}");
                records.push(ProcessRecord {
                    path: album.album_dir.clone(),
                    status: ProcessStatus::AlbumFailed,
                    query,
                    reason: format!("专辑搜索请求失败: {e}"),
                });
                continue;
            }
        };

        let best = match select_best_album(&query, &candidates, 0.55) {
            Ok(b) => b,
            Err(reason) => {
                println!("  [FAIL] 专辑匹配失败: {reason}");
                records.push(ProcessRecord {
                    path: album.album_dir.clone(),
                    status: ProcessStatus::AlbumFailed,
                    query,
                    reason,
                });
                continue;
            }
        };

        let remote_album = match client.get_album_detail(best.album_id) {
            Ok(a) => a,
            Err(e) => {
                println!("  [FAIL] 获取专辑详情失败: {e}");
                records.push(ProcessRecord {
                    path: album.album_dir.clone(),
                    status: ProcessStatus::AlbumFailed,
                    query,
                    reason: format!("获取专辑详情失败: {e}"),
                });
                continue;
            }
        };

        println!(
            "  [MATCH] {} (ID: {}, 曲目数: {})",
            remote_album.name,
            remote_album.album_id,
            remote_album.tracks.len()
        );

        for disc in &album.discs {
            if album.is_multi_disc {
                println!("  [DISC] {}", disc.disc_label);
            }
            let min_width = disc.tracks.len().to_string().len().max(2);
            let aligned = align_disc_tracks(disc, &remote_album.tracks);
            for (idx, (local, remote_opt)) in aligned.into_iter().enumerate() {
                let Some(remote) = remote_opt else {
                    println!("    [FAIL] {} -> 未匹配到远端曲目", local.path.display());
                    records.push(ProcessRecord {
                        path: local.path.clone(),
                        status: ProcessStatus::TrackFailed,
                        query: query.clone(),
                        reason: "曲目无法与远端专辑曲目对齐".to_string(),
                    });
                    continue;
                };

                let track_index = local
                    .track_no
                    .unwrap_or(remote.track_no.max((idx + 1) as u32));
                let singer = remote.artists.join(", ");
                let lrc_name = render_lrc_filename(
                    track_index,
                    &remote.name,
                    &singer,
                    &remote.album_name,
                    remote.song_id,
                    &opts.template,
                    min_width,
                );
                let out_path = disc.directory.join(&lrc_name);

                if out_path.exists() && opts.on_existing == OnExisting::Skip {
                    println!("    [SKIP] {} (已存在)", lrc_name);
                    records.push(ProcessRecord {
                        path: out_path,
                        status: ProcessStatus::SkippedExisting,
                        query: query.clone(),
                        reason: "已存在 .lrc 文件".to_string(),
                    });
                    continue;
                }

                let payload = match client.get_lyric(remote.song_id) {
                    Ok(p) => p,
                    Err(e) => {
                        println!("    [FAIL] {} -> 歌词拉取失败: {e}", lrc_name);
                        records.push(ProcessRecord {
                            path: local.path.clone(),
                            status: ProcessStatus::TrackFailed,
                            query: query.clone(),
                            reason: format!("歌词接口请求异常: {e}"),
                        });
                        continue;
                    }
                };

                if is_instrumental_or_empty(&payload) {
                    if opts.write_instrumental && !opts.dry_run {
                        let _ = fs::write(&out_path, "[00:00.00]纯音乐 / 无歌词\n".as_bytes());
                    }
                    println!("    [NO_LYRIC] {} (纯音乐或无歌词)", lrc_name);
                    records.push(ProcessRecord {
                        path: local.path.clone(),
                        status: ProcessStatus::SkippedNoLyric,
                        query: query.clone(),
                        reason: "纯音乐或无歌词".to_string(),
                    });
                    continue;
                }

                let merged = merge_bilingual_lrc(&payload.orig_lyric, &payload.trans_lyric, false);
                if !opts.dry_run {
                    if let Err(e) = fs::write(&out_path, merged.as_bytes()) {
                        println!("    [FAIL] {} -> 写入失败: {e}", lrc_name);
                        records.push(ProcessRecord {
                            path: out_path,
                            status: ProcessStatus::TrackFailed,
                            query: query.clone(),
                            reason: format!("写入文件失败: {e}"),
                        });
                        continue;
                    }
                }
                println!("    [OK] {}", lrc_name);
                records.push(ProcessRecord {
                    path: out_path,
                    status: ProcessStatus::Success,
                    query: query.clone(),
                    reason: String::new(),
                });
            }
        }
    }

    print_summary(&records);
    records
}

fn write_track_lyric(
    client: &dyn NeteaseClient,
    remote: &RemoteTrack,
    out_dir: &Path,
    file_name: &str,
    query: &str,
    opts: &RunOptions,
    records: &mut Vec<ProcessRecord>,
) {
    let out_path = out_dir.join(file_name);

    if out_path.exists() && opts.on_existing == OnExisting::Skip {
        println!("  [SKIP] {file_name} (已存在)");
        records.push(ProcessRecord {
            path: out_path,
            status: ProcessStatus::SkippedExisting,
            query: query.to_string(),
            reason: "已存在 .lrc 文件".to_string(),
        });
        return;
    }

    let payload = match client.get_lyric(remote.song_id) {
        Ok(p) => p,
        Err(e) => {
            println!("  [FAIL] {file_name} -> 歌词拉取失败: {e}");
            records.push(ProcessRecord {
                path: out_path,
                status: ProcessStatus::TrackFailed,
                query: query.to_string(),
                reason: format!("歌词接口请求异常: {e}"),
            });
            return;
        }
    };

    if is_instrumental_or_empty(&payload) {
        if opts.write_instrumental && !opts.dry_run {
            let _ = fs::write(&out_path, "[00:00.00]纯音乐 / 无歌词\n".as_bytes());
        }
        println!("  [NO_LYRIC] {file_name} (纯音乐或无歌词)");
        records.push(ProcessRecord {
            path: out_path,
            status: ProcessStatus::SkippedNoLyric,
            query: query.to_string(),
            reason: "纯音乐或无歌词".to_string(),
        });
        return;
    }

    let merged = merge_bilingual_lrc(&payload.orig_lyric, &payload.trans_lyric, false);
    if opts.dry_run {
        println!("  [DRY_RUN] -> {}", out_path.display());
    } else {
        if let Err(e) = fs::write(&out_path, merged.as_bytes()) {
            println!("  [FAIL] {file_name} -> 写入失败: {e}");
            records.push(ProcessRecord {
                path: out_path,
                status: ProcessStatus::TrackFailed,
                query: query.to_string(),
                reason: format!("写入文件失败: {e}"),
            });
            return;
        }
        println!("  [OK] {file_name}");
    }
    records.push(ProcessRecord {
        path: out_path,
        status: ProcessStatus::Success,
        query: query.to_string(),
        reason: String::new(),
    });
}

/// 直接根据网易云单曲 / 专辑链接下载歌词到指定目录。
pub fn run_link(
    resource: &NeteaseResource,
    out_dir: &Path,
    client: &dyn NeteaseClient,
    opts: &RunOptions,
) -> Vec<ProcessRecord> {
    let mut records = Vec::new();
    let query = match resource {
        NeteaseResource::Song(id) => format!("song:{id}"),
        NeteaseResource::Album(id) => format!("album:{id}"),
    };

    if !opts.dry_run {
        if let Err(e) = fs::create_dir_all(out_dir) {
            println!("[FAIL] 无法创建输出目录 {}: {e}", out_dir.display());
            records.push(ProcessRecord {
                path: out_dir.to_path_buf(),
                status: ProcessStatus::AlbumFailed,
                query,
                reason: format!("无法创建输出目录: {e}"),
            });
            print_summary(&records);
            return records;
        }
    }

    match resource {
        NeteaseResource::Song(song_id) => {
            println!("[LINK] 单曲 (ID: {song_id}) -> {}", out_dir.display());
            let track = match client.get_song_detail(*song_id) {
                Ok(t) => t,
                Err(e) => {
                    println!("  [FAIL] 获取单曲信息失败: {e}");
                    records.push(ProcessRecord {
                        path: out_dir.to_path_buf(),
                        status: ProcessStatus::TrackFailed,
                        query,
                        reason: format!("获取单曲信息失败: {e}"),
                    });
                    print_summary(&records);
                    return records;
                }
            };
            let singer = track.artists.join(", ");
            println!("  [MATCH] {} - {}", singer, track.name);
            let file_name = render_lrc_filename(
                track.track_no.max(1),
                &track.name,
                &singer,
                &track.album_name,
                track.song_id,
                &opts.template,
                2,
            );
            write_track_lyric(
                client,
                &track,
                out_dir,
                &file_name,
                &query,
                opts,
                &mut records,
            );
        }
        NeteaseResource::Album(album_id) => {
            println!("[LINK] 专辑 (ID: {album_id}) -> {}", out_dir.display());
            let album = match client.get_album_detail(*album_id) {
                Ok(a) => a,
                Err(e) => {
                    println!("  [FAIL] 获取专辑详情失败: {e}");
                    records.push(ProcessRecord {
                        path: out_dir.to_path_buf(),
                        status: ProcessStatus::AlbumFailed,
                        query,
                        reason: format!("获取专辑详情失败: {e}"),
                    });
                    print_summary(&records);
                    return records;
                }
            };
            let singer = album.artists.join(", ");
            println!(
                "  [MATCH] {} - {} (曲目数: {})",
                singer,
                album.name,
                album.tracks.len()
            );

            let multi_disc = album
                .tracks
                .iter()
                .map(|t| t.disc_no)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                > 1;
            let min_width = album.tracks.len().to_string().len().max(2);

            for track in &album.tracks {
                let track_singer = if track.artists.is_empty() {
                    singer.clone()
                } else {
                    track.artists.join(", ")
                };
                let mut file_name = render_lrc_filename(
                    track.track_no.max(1),
                    &track.name,
                    &track_singer,
                    &track.album_name,
                    track.song_id,
                    &opts.template,
                    min_width,
                );
                if multi_disc {
                    file_name = format!("{}-{}", track.disc_no, file_name);
                    println!("  [DISC {}] {}", track.disc_no, track.name);
                }
                write_track_lyric(
                    client,
                    track,
                    out_dir,
                    &file_name,
                    &query,
                    opts,
                    &mut records,
                );
            }
        }
    }

    print_summary(&records);
    records
}

pub fn print_summary(records: &[ProcessRecord]) {
    let ok = records
        .iter()
        .filter(|r| r.status == ProcessStatus::Success)
        .count();
    let skip_ex = records
        .iter()
        .filter(|r| r.status == ProcessStatus::SkippedExisting)
        .count();
    let skip_nl = records
        .iter()
        .filter(|r| r.status == ProcessStatus::SkippedNoLyric)
        .count();
    let failed: Vec<_> = records
        .iter()
        .filter(|r| {
            matches!(
                r.status,
                ProcessStatus::TrackFailed | ProcessStatus::AlbumFailed | ProcessStatus::DiscFailed
            )
        })
        .collect();

    println!("\n================ 处理结果汇总 ================");
    println!(
        "成功: {} | 跳过(已有): {} | 跳过(无歌词/纯音乐): {} | 失败: {}",
        ok,
        skip_ex,
        skip_nl,
        failed.len()
    );
    if !failed.is_empty() {
        println!("\n失败明细:");
        for f in failed {
            println!(
                "  - [{}] 关键词: '{}' | 原因: {}",
                f.path.display(),
                f.query,
                f.reason
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{LyricPayload, RemoteAlbum, RemoteTrack, SearchAlbumCandidate};
    use crate::naming::DEFAULT_TEMPLATE;
    use anyhow::Result;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct FakeClient;

    impl NeteaseClient for FakeClient {
        fn search_albums(
            &self,
            _keyword: &str,
            _limit: usize,
        ) -> Result<Vec<SearchAlbumCandidate>> {
            Ok(vec![SearchAlbumCandidate {
                album_id: 1,
                name: "Test Album".into(),
                artist_name: "Artist".into(),
                size: 2,
            }])
        }

        fn get_album_detail(&self, _album_id: u64) -> Result<RemoteAlbum> {
            Ok(RemoteAlbum {
                album_id: 1,
                name: "Test Album".into(),
                artists: vec!["Artist".into()],
                tracks: vec![
                    RemoteTrack {
                        song_id: 10,
                        name: "荊の城".into(),
                        artists: vec!["Artist".into()],
                        album_name: "Test Album".into(),
                        track_no: 1,
                        disc_no: 1,
                    },
                    RemoteTrack {
                        song_id: 11,
                        name: "Instrumental".into(),
                        artists: vec!["Artist".into()],
                        album_name: "Test Album".into(),
                        track_no: 2,
                        disc_no: 1,
                    },
                ],
            })
        }

        fn get_song_detail(&self, song_id: u64) -> Result<RemoteTrack> {
            Ok(RemoteTrack {
                song_id,
                name: "Single Song".into(),
                artists: vec!["Artist".into()],
                album_name: "Test Album".into(),
                track_no: 1,
                disc_no: 1,
            })
        }

        fn get_lyric(&self, song_id: u64) -> Result<LyricPayload> {
            if song_id == 10 {
                Ok(LyricPayload {
                    orig_lyric: "[00:01.00]日文歌词".into(),
                    trans_lyric: "[00:01.00]中文译文".into(),
                    nolyric: false,
                    uncollected: false,
                })
            } else {
                Ok(LyricPayload {
                    nolyric: true,
                    ..Default::default()
                })
            }
        }
    }

    #[test]
    fn test_end_to_end_write_utf8_and_skip_instrumental() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("ncm_lrc_runner_{}", nanos));
        let album = tmp.join("Artist - Test Album");
        fs::create_dir_all(&album).unwrap();
        fs::write(album.join("01. 荊の城.flac"), b"").unwrap();
        fs::write(album.join("02. Instrumental.flac"), b"").unwrap();

        let opts = RunOptions {
            on_existing: OnExisting::Skip,
            template: DEFAULT_TEMPLATE.to_string(),
            dry_run: false,
            write_instrumental: false,
        };
        let records = run_pipeline(&album, &FakeClient, &opts);
        let lrc_path = album.join("01. 荊の城.lrc");
        assert!(lrc_path.exists());
        assert_eq!(
            fs::read_to_string(&lrc_path).unwrap(),
            "[00:01.00]日文歌词\n[00:01.00]中文译文\n"
        );
        assert!(!album.join("02. Instrumental.lrc").exists());
        assert_eq!(records[0].status, ProcessStatus::Success);
        assert_eq!(records[1].status, ProcessStatus::SkippedNoLyric);
        let _ = fs::remove_dir_all(&tmp);
    }

    struct MultiDiscClient;

    impl NeteaseClient for MultiDiscClient {
        fn search_albums(&self, _: &str, _: usize) -> Result<Vec<SearchAlbumCandidate>> {
            Ok(vec![])
        }

        fn get_album_detail(&self, album_id: u64) -> Result<RemoteAlbum> {
            let mk = |id, name: &str, no, disc| RemoteTrack {
                song_id: id,
                name: name.into(),
                artists: vec!["Artist".into()],
                album_name: "Multi Album".into(),
                track_no: no,
                disc_no: disc,
            };
            Ok(RemoteAlbum {
                album_id,
                name: "Multi Album".into(),
                artists: vec!["Artist".into()],
                tracks: vec![mk(10, "Disc One Song", 1, 1), mk(10, "Disc Two Song", 1, 2)],
            })
        }

        fn get_song_detail(&self, song_id: u64) -> Result<RemoteTrack> {
            Ok(RemoteTrack {
                song_id,
                name: "Disc One Song".into(),
                artists: vec!["Artist".into()],
                album_name: "Multi Album".into(),
                track_no: 1,
                disc_no: 1,
            })
        }

        fn get_lyric(&self, _song_id: u64) -> Result<LyricPayload> {
            Ok(LyricPayload {
                orig_lyric: "[00:01.00]line".into(),
                trans_lyric: "[00:01.00]译文".into(),
                ..Default::default()
            })
        }
    }

    fn temp_out(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("ncm_lrc_link_{label}_{nanos}"))
    }

    #[test]
    fn test_run_link_single_song_uses_name_template() {
        let out = temp_out("song");
        let opts = RunOptions {
            on_existing: OnExisting::Skip,
            template: "${name}".to_string(),
            dry_run: false,
            write_instrumental: false,
        };
        let records = run_link(&NeteaseResource::Song(10), &out, &FakeClient, &opts);
        let path = out.join("Single Song.lrc");
        assert!(path.exists());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[00:01.00]日文歌词\n[00:01.00]中文译文\n"
        );
        assert_eq!(records[0].status, ProcessStatus::Success);
        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn test_run_link_album_prefixes_disc_when_multi_disc() {
        let out = temp_out("album");
        let opts = RunOptions {
            on_existing: OnExisting::Skip,
            template: DEFAULT_TEMPLATE.to_string(),
            dry_run: false,
            write_instrumental: false,
        };
        let records = run_link(&NeteaseResource::Album(99), &out, &MultiDiscClient, &opts);
        assert!(out.join("1-01. Disc One Song.lrc").exists());
        assert!(out.join("2-01. Disc Two Song.lrc").exists());
        assert_eq!(records.len(), 2);
        assert!(records.iter().all(|r| r.status == ProcessStatus::Success));
        let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn test_run_link_dry_run_writes_nothing() {
        let out = temp_out("dry");
        let opts = RunOptions {
            on_existing: OnExisting::Skip,
            template: "${name}".to_string(),
            dry_run: true,
            write_instrumental: false,
        };
        let records = run_link(&NeteaseResource::Song(10), &out, &FakeClient, &opts);
        assert!(!out.exists());
        assert_eq!(records[0].status, ProcessStatus::Success);
    }
}
