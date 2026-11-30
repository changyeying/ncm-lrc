use crate::models::{AlbumTarget, DiscTarget, LocalTrack};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

const AUDIO_EXTS: &[&str] = &[
    "flac", "mp3", "wav", "ape", "m4a", "aac", "ogg", "opus", "wma", "alac", "dsf", "dff",
];

const NON_AUDIO_DIR_KEYWORDS: &[&str] = &[
    "scans", "scan", "booklet", "booklets", "covers", "cover", "artwork", "artworks", "bk",
    "extras", "extra", "data", "扫图", "特典", "附录", "资料",
];

fn disc_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)(?:cd|disc|disk|分盘|碟)[\s._-]*(\d+)").unwrap())
}

fn track_prefix_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d{1,3})[\s._-]+(.+)$").unwrap())
}

pub fn is_ignored_dir(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim()
        .to_lowercase();
    if name.is_empty() || name.starts_with('.') {
        return true;
    }
    NON_AUDIO_DIR_KEYWORDS.contains(&name.as_str())
}

pub fn parse_disc_no(dir_name: &str) -> Option<u32> {
    disc_re()
        .captures(dir_name)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok())
}

pub fn list_audio_tracks(dir: &Path) -> Vec<LocalTrack> {
    let mut tracks = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return tracks;
    };
    let mut paths: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if !path.is_file() {
            continue;
        }
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        if !AUDIO_EXTS.contains(&ext.as_str()) {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if let Some(caps) = track_prefix_re().captures(&stem) {
            let track_no = caps[1].parse::<u32>().ok();
            let title_guess = caps[2].trim().to_string();
            tracks.push(LocalTrack {
                path,
                track_no,
                title_guess,
            });
        } else {
            tracks.push(LocalTrack {
                path,
                track_no: None,
                title_guess: stem,
            });
        }
    }
    tracks
}

fn collect_disc_subdirs(album_dir: &Path) -> Vec<DiscTarget> {
    let mut discs = Vec::new();
    let Ok(entries) = fs::read_dir(album_dir) else {
        return discs;
    };
    let mut subdirs: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();

    for sub in subdirs {
        if is_ignored_dir(&sub) {
            continue;
        }
        let label = sub
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        let Some(disc_no) = parse_disc_no(&label) else {
            continue;
        };
        let tracks = list_audio_tracks(&sub);
        if !tracks.is_empty() {
            discs.push(DiscTarget {
                directory: sub,
                disc_no: Some(disc_no),
                disc_label: label,
                tracks,
            });
        }
    }
    discs.sort_by_key(|d| (d.disc_no.unwrap_or(0), d.disc_label.clone()));
    discs
}

pub fn scan_target(root: &Path) -> Vec<AlbumTarget> {
    let abs = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    if !abs.is_dir() {
        return Vec::new();
    }
    let dir_name = abs
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    let direct_tracks = list_audio_tracks(&abs);
    let direct_disc_no = parse_disc_no(&dir_name);

    // Case 1: 在分碟文件夹内部启动
    if !direct_tracks.is_empty() && direct_disc_no.is_some() {
        let parent_dir = abs.parent().unwrap_or(&abs).to_path_buf();
        let parent_name = parent_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&dir_name)
            .to_string();
        return vec![AlbumTarget {
            album_dir: parent_dir,
            album_query_dir_name: parent_name,
            discs: vec![DiscTarget {
                directory: abs,
                disc_no: direct_disc_no,
                disc_label: dir_name,
                tracks: direct_tracks,
            }],
            is_multi_disc: true,
        }];
    }

    // Case 2: 在专辑文件夹内部启动（多碟或单碟）
    let sub_discs = collect_disc_subdirs(&abs);
    if !sub_discs.is_empty() {
        return vec![AlbumTarget {
            album_dir: abs,
            album_query_dir_name: dir_name,
            discs: sub_discs,
            is_multi_disc: true,
        }];
    }
    if !direct_tracks.is_empty() {
        return vec![AlbumTarget {
            album_dir: abs.clone(),
            album_query_dir_name: dir_name.clone(),
            discs: vec![DiscTarget {
                directory: abs,
                disc_no: None,
                disc_label: dir_name,
                tracks: direct_tracks,
            }],
            is_multi_disc: false,
        }];
    }

    // Case 3: 在音乐库根目录启动，向下扫描
    let mut results = Vec::new();
    let Ok(entries) = fs::read_dir(&abs) else {
        return results;
    };
    let mut subdirs: Vec<_> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    subdirs.sort();
    for sub in subdirs {
        if is_ignored_dir(&sub) {
            continue;
        }
        results.extend(scan_target(&sub));
    }
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(label: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ncm_lrc_test_{}_{}", label, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).unwrap();
        }
        fs::write(path, b"").unwrap();
    }

    #[test]
    fn test_scan_album_with_discs_and_ignore_extras() {
        let tmp = make_temp_dir("album_discs");
        let album = tmp.join("凋叶棕 - 辿／誘");
        touch(&album.join("辿 (CD1)").join("01. Track A.flac"));
        touch(&album.join("誘 (CD2)").join("01. Track B.flac"));
        touch(&album.join("Scans").join("booklet.jpg"));
        touch(&album.join("特典").join("bonus.mp3"));

        let albums = scan_target(&album);
        assert_eq!(albums.len(), 1);
        assert!(albums[0].is_multi_disc);
        let disc_nos: Vec<_> = albums[0].discs.iter().map(|d| d.disc_no).collect();
        assert_eq!(disc_nos, vec![Some(1), Some(2)]);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_scan_from_disc_dir_uses_parent_album_name() {
        let tmp = make_temp_dir("from_disc");
        let disc1 = tmp.join("凋叶棕 - 辿／誘").join("辿 (CD1)");
        touch(&disc1.join("03. 荊の城.flac"));

        let albums = scan_target(&disc1);
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].album_query_dir_name, "凋叶棕 - 辿／誘");
        assert_eq!(albums[0].discs[0].disc_no, Some(1));
        assert_eq!(albums[0].discs[0].tracks[0].track_no, Some(3));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_scan_from_library_root() {
        let tmp = make_temp_dir("lib_root");
        touch(&tmp.join("Album One").join("01. Song.mp3"));
        touch(&tmp.join("Album Two").join("Disc 1").join("01. A.flac"));
        touch(&tmp.join("Album Two").join("Disc 2").join("01. B.flac"));
        touch(&tmp.join("EmptyFolder").join("readme.txt"));

        let albums = scan_target(&tmp);
        let mut names: Vec<_> = albums
            .iter()
            .map(|a| a.album_query_dir_name.clone())
            .collect();
        names.sort();
        assert_eq!(names, vec!["Album One", "Album Two"]);
        let _ = fs::remove_dir_all(&tmp);
    }
}
