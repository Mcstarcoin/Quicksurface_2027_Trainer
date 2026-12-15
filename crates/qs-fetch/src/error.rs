use std::path::PathBuf;

/// Everything that can go wrong while fetching a sample.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    #[error("unknown sample id `{0}`")]
    UnknownSample(String),
    #[error("sample `{0}` is not downloaded yet and offline mode is on")]
    Offline(String),
    #[error("sample `{id}` has no download URLs")]
    NoUrls { id: String },
    #[error("every download source for `{id}` failed; last error: {last}")]
    AllSourcesFailed { id: String, last: String },
    #[error("zip contains an unsafe path `{0}`; refusing to unpack it")]
    UnsafeZipPath(String),
    #[error("zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("i/o error on {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("could not build the HTTP client: {0}")]
    Client(String),
    #[error("bad samples registry: {0}")]
    Registry(String),
    #[error("unknown download target `{0}` (not a sample id, lesson slug, module id or `all`)")]
    UnknownTarget(String),
    #[error("background task failed: {0}")]
    Task(String),
}

impl FetchError {
    pub(crate) fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        FetchError::Io {
            path: path.into(),
            source,
        }
    }
}

pub type Result<T, E = FetchError> = std::result::Result<T, E>;
