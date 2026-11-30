use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTrack {
    pub path: PathBuf,
    pub track_no: Option<u32>,
    pub title_guess: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscTarget {
    pub directory: PathBuf,
    pub disc_no: Option<u32>,
    pub disc_label: String,
    pub tracks: Vec<LocalTrack>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumTarget {
    pub album_dir: PathBuf,
    pub album_query_dir_name: String,
    pub discs: Vec<DiscTarget>,
    pub is_multi_disc: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchAlbumCandidate {
    pub album_id: u64,
    pub name: String,
    pub artist_name: String,
    pub size: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteTrack {
    pub song_id: u64,
    pub name: String,
    pub artists: Vec<String>,
    pub album_name: String,
    pub track_no: u32,
    pub disc_no: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteAlbum {
    pub album_id: u64,
    pub name: String,
    pub artists: Vec<String>,
    pub tracks: Vec<RemoteTrack>,
}

#[derive(Debug, Clone, Default)]
pub struct LyricPayload {
    pub orig_lyric: String,
    pub trans_lyric: String,
    pub nolyric: bool,
    pub uncollected: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessStatus {
    Success,
    SkippedExisting,
    SkippedNoLyric,
    TrackFailed,
    AlbumFailed,
    DiscFailed,
}

#[derive(Debug, Clone)]
pub struct ProcessRecord {
    pub path: PathBuf,
    pub status: ProcessStatus,
    pub query: String,
    pub reason: String,
}
