use crate::models::{DiscTarget, LocalTrack, RemoteTrack, SearchAlbumCandidate};
use regex::Regex;
use std::collections::HashMap;
use std::sync::OnceLock;
use strsim::normalized_levenshtein;
use unicode_normalization::UnicodeNormalization;

fn bracket_tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\[(?:flac|mp3|wav|ape|aac|alac|24bit|hi-res|web|cd|eac).*?\]|\((?:19|20)\d{2}\)|【.*?】")
            .unwrap()
    })
}

fn multi_space_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
}

pub fn normalize_text(text: &str) -> String {
    text.nfkc().collect::<String>().trim().to_string()
}

pub fn clean_album_query(dir_name: &str) -> String {
    let norm = normalize_text(dir_name);
    let no_tags = bracket_tag_re().replace_all(&norm, " ");
    let no_sep = no_tags.replace(" - ", " ");
    multi_space_re()
        .replace_all(&no_sep, " ")
        .trim()
        .to_string()
}

pub fn select_best_album<'a>(
    query: &str,
    candidates: &'a [SearchAlbumCandidate],
    min_score: f64,
) -> Result<&'a SearchAlbumCandidate, String> {
    if candidates.is_empty() {
        return Err("无搜索结果".to_string());
    }
    let q_norm = normalize_text(query).to_lowercase();
    let mut scored: Vec<(f64, &SearchAlbumCandidate)> = candidates
        .iter()
        .map(|c| {
            let title = normalize_text(&c.name).to_lowercase();
            let artist = normalize_text(&c.artist_name).to_lowercase();
            let combo = format!("{} {}", artist, title).trim().to_string();
            let score = normalized_levenshtein(&q_norm, &title)
                .max(normalized_levenshtein(&q_norm, &combo));
            (score, c)
        })
        .collect();

    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let (best_score, best) = scored[0];
    if best_score < min_score {
        return Err(format!(
            "最高匹配度过低 ({:.2} < {:.2})",
            best_score, min_score
        ));
    }
    if scored.len() > 1 && (best_score - scored[1].0) < 0.03 && best_score < 0.90 {
        return Err("候选专辑区分度不足，结果不明确".to_string());
    }
    Ok(best)
}

pub fn align_disc_tracks<'a>(
    disc: &'a DiscTarget,
    remote_tracks: &'a [RemoteTrack],
) -> Vec<(&'a LocalTrack, Option<&'a RemoteTrack>)> {
    let disc_pool: Vec<&RemoteTrack> = if let Some(dno) = disc.disc_no {
        let filtered: Vec<_> = remote_tracks.iter().filter(|t| t.disc_no == dno).collect();
        if filtered.is_empty() {
            remote_tracks.iter().collect()
        } else {
            filtered
        }
    } else {
        remote_tracks.iter().collect()
    };

    let by_no: HashMap<u32, &RemoteTrack> = disc_pool.iter().map(|t| (t.track_no, *t)).collect();

    disc.tracks
        .iter()
        .map(|local| {
            let mut matched = local.track_no.and_then(|no| by_no.get(&no).copied());
            if matched.is_none() {
                let local_norm = normalize_text(&local.title_guess).to_lowercase();
                let mut best_ratio = 0.0;
                let mut best_track = None;
                for &rt in &disc_pool {
                    let rt_norm = normalize_text(&rt.name).to_lowercase();
                    let ratio = normalized_levenshtein(&local_norm, &rt_norm);
                    if ratio > best_ratio {
                        best_ratio = ratio;
                        best_track = Some(rt);
                    }
                }
                if best_ratio >= 0.65 {
                    matched = best_track;
                }
            }
            (local, matched)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_clean_album_query() {
        assert_eq!(
            clean_album_query("凋叶棕 - 辿／誘 [FLAC] (2015)"),
            "凋叶棕 辿/誘"
        );
    }

    #[test]
    fn test_align_disc_tracks_isolates_disc_numbers() {
        let disc2 = DiscTarget {
            directory: PathBuf::from("disc2"),
            disc_no: Some(2),
            disc_label: "誘 (CD2)".to_string(),
            tracks: vec![LocalTrack {
                path: PathBuf::from("01. Song B.flac"),
                track_no: Some(1),
                title_guess: "Song B".to_string(),
            }],
        };
        let remote = vec![
            RemoteTrack {
                song_id: 101,
                name: "Song A".into(),
                artists: vec!["Artist".into()],
                album_name: "Album".into(),
                track_no: 1,
                disc_no: 1,
            },
            RemoteTrack {
                song_id: 201,
                name: "Song B".into(),
                artists: vec!["Artist".into()],
                album_name: "Album".into(),
                track_no: 1,
                disc_no: 2,
            },
        ];
        let aligned = align_disc_tracks(&disc2, &remote);
        assert_eq!(aligned[0].1.unwrap().song_id, 201);
    }

    #[test]
    fn test_reject_low_score_candidate() {
        let cands = vec![SearchAlbumCandidate {
            album_id: 1,
            name: "Completely Unrelated".into(),
            artist_name: "Nobody".into(),
            size: 10,
        }];
        assert!(select_best_album("凋叶棕 辿", &cands, 0.55).is_err());
    }
}
