//! Non-destructive file metadata cleaner for the Privacy bot (Balam).
//!
//! Strips identifying metadata (EXIF/GPS/camera/author/XMP/IPTC/comments in JPEG;
//! tEXt/iTXt/zTXt/eXIf/tIME chunks in PNG) by writing a cleaned copy and ALWAYS
//! leaving the original file untouched.

use super::runner::CommandRunner;
use super::PreviewChange;
use lillith_core::soul_contract::ClickConfirm;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static META_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// Supported metadata cleaning strategy for a picked file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetadataFormat {
    Jpeg,
    Png,
    Unsupported,
}

/// Read-only inspection result for one user-picked file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataReport {
    pub source: PathBuf,
    pub destination: PathBuf,
    pub format: MetadataFormat,
    pub found_tags: Vec<String>,
    pub bytes_to_strip: usize,
    pub missing_tool_note: Option<String>,
}

/// Preview of metadata cleaning before the user clicks Yes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataPlan {
    pub report: MetadataReport,
    pub change: PreviewChange,
}

/// Errors from metadata inspection or cleaning.
#[derive(Debug)]
pub enum MetadataError {
    ApprovalRequired,
    WouldOverwriteOriginal,
    DestinationExists(PathBuf),
    Unsupported(String),
    InvalidFile {
        format: &'static str,
        detail: String,
    },
    Io(std::io::Error),
}

/// Computes a default non-destructive output path (e.g. photo.jpg -> photo.clean.jpg).
pub fn default_clean_path(source: &Path) -> PathBuf {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = source.extension().and_then(|s| s.to_str());
    let name = match ext {
        Some(e) if !e.is_empty() => format!("{stem}.clean.{e}"),
        _ => format!("{stem}.clean"),
    };
    source.with_file_name(name)
}

/// Read-only inspection of a file's metadata without modifying it.
pub fn inspect_metadata(
    source: &Path,
    destination: Option<&Path>,
    runner: &dyn CommandRunner,
) -> Result<MetadataReport, MetadataError> {
    let dst = destination
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_clean_path(source));
    validate_source_and_destination(source, &dst)?;
    let bytes = std::fs::read(source)?;
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let (found_tags, bytes_to_strip, _) = strip_jpeg_bytes(&bytes)?;
        return Ok(MetadataReport {
            source: source.to_path_buf(),
            destination: dst,
            format: MetadataFormat::Jpeg,
            found_tags,
            bytes_to_strip,
            missing_tool_note: None,
        });
    }
    if bytes.len() >= 8 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        let (found_tags, bytes_to_strip, _) = strip_png_bytes(&bytes)?;
        return Ok(MetadataReport {
            source: source.to_path_buf(),
            destination: dst,
            format: MetadataFormat::Png,
            found_tags,
            bytes_to_strip,
            missing_tool_note: None,
        });
    }

    let note = if runner.which("exiftool") {
        Some("Unsupported by built-in cleaner; exiftool is installed for manual review.".into())
    } else {
        Some(
            "Unsupported file type (built-in cleaner handles JPEG and PNG; exiftool is not installed)."
                .into(),
        )
    };
    Ok(MetadataReport {
        source: source.to_path_buf(),
        destination: dst,
        format: MetadataFormat::Unsupported,
        found_tags: Vec::new(),
        bytes_to_strip: 0,
        missing_tool_note: note,
    })
}

/// Builds a preview showing old metadata vs cleaned copy destination.
pub fn plan_metadata_clean(report: MetadataReport) -> Result<MetadataPlan, MetadataError> {
    if report.format == MetadataFormat::Unsupported {
        return Err(MetadataError::Unsupported(
            report
                .missing_tool_note
                .unwrap_or_else(|| "unsupported format".into()),
        ));
    }
    let old_value = if report.found_tags.is_empty() {
        "no identifying metadata found".into()
    } else {
        format!(
            "{} ({} bytes)",
            report.found_tags.join(", "),
            report.bytes_to_strip
        )
    };
    let new_value = format!(
        "0 metadata segments -> new copy at {} (original untouched)",
        report.destination.display()
    );
    let change = PreviewChange {
        item: report.source.display().to_string(),
        field: "file metadata (EXIF/GPS/author/device)".into(),
        old_value,
        new_value,
        requires_admin: false,
        warning: None,
    };
    Ok(MetadataPlan { report, change })
}

/// Writes the cleaned copy ONLY after a mouse ClickConfirm, leaving the original untouched.
pub fn apply_metadata_clean(
    plan: &MetadataPlan,
    click: Option<&ClickConfirm>,
) -> Result<PathBuf, MetadataError> {
    if click.is_none() {
        return Err(MetadataError::ApprovalRequired);
    }
    validate_source_and_destination(&plan.report.source, &plan.report.destination)?;
    let bytes = std::fs::read(&plan.report.source)?;
    let cleaned = match plan.report.format {
        MetadataFormat::Jpeg => strip_jpeg_bytes(&bytes)?.2,
        MetadataFormat::Png => strip_png_bytes(&bytes)?.2,
        MetadataFormat::Unsupported => {
            return Err(MetadataError::Unsupported("unsupported format".into()));
        }
    };

    write_exclusive_no_overwrite(&plan.report.destination, &cleaned)?;
    Ok(plan.report.destination.clone())
}

fn strip_jpeg_bytes(data: &[u8]) -> Result<(Vec<String>, usize, Vec<u8>), MetadataError> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return Err(MetadataError::InvalidFile {
            format: "JPEG",
            detail: "missing SOI marker".into(),
        });
    }
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&data[..2]);
    let mut found = Vec::new();
    let mut stripped_bytes = 0usize;
    let mut i = 2usize;

    while i < data.len() {
        if data[i] != 0xFF {
            return Err(MetadataError::InvalidFile {
                format: "JPEG",
                detail: format!("expected 0xFF marker at offset {i}"),
            });
        }
        while i < data.len() && data[i] == 0xFF {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        let marker = data[i];
        i += 1;

        if marker == 0xD9 {
            out.push(0xFF);
            out.push(marker);
            break;
        }
        if marker == 0xDA {
            out.push(0xFF);
            out.push(marker);
            out.extend_from_slice(&data[i..]);
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            out.push(0xFF);
            out.push(marker);
            continue;
        }

        if i + 2 > data.len() {
            return Err(MetadataError::InvalidFile {
                format: "JPEG",
                detail: "truncated segment length".into(),
            });
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > data.len() {
            return Err(MetadataError::InvalidFile {
                format: "JPEG",
                detail: "invalid segment length".into(),
            });
        }
        let seg_end = i + seg_len;
        let strip = matches!(marker, 0xE1 | 0xEC | 0xED | 0xFE);
        if strip {
            let label = match marker {
                0xE1 => "EXIF/GPS/XMP (APP1)",
                0xEC => "APP12",
                0xED => "IPTC (APP13)",
                0xFE => "Comment (COM)",
                _ => "Metadata",
            };
            found.push(label.to_string());
            stripped_bytes += 2 + seg_len;
        } else {
            out.push(0xFF);
            out.push(marker);
            out.extend_from_slice(&data[i..seg_end]);
        }
        i = seg_end;
    }

    Ok((found, stripped_bytes, out))
}

fn strip_png_bytes(data: &[u8]) -> Result<(Vec<String>, usize, Vec<u8>), MetadataError> {
    if data.len() < 8 || &data[..8] != b"\x89PNG\r\n\x1a\n" {
        return Err(MetadataError::InvalidFile {
            format: "PNG",
            detail: "missing PNG signature".into(),
        });
    }
    let mut out = Vec::with_capacity(data.len());
    out.extend_from_slice(&data[..8]);
    let mut found = Vec::new();
    let mut stripped_bytes = 0usize;
    let mut i = 8usize;

    while i + 12 <= data.len() {
        let len = u32::from_be_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
        let chunk_end = i
            .checked_add(12)
            .and_then(|v| v.checked_add(len))
            .ok_or_else(|| MetadataError::InvalidFile {
                format: "PNG",
                detail: "chunk length overflow".into(),
            })?;
        if chunk_end > data.len() {
            return Err(MetadataError::InvalidFile {
                format: "PNG",
                detail: "truncated chunk".into(),
            });
        }
        let kind = &data[i + 4..i + 8];
        let strip = matches!(kind, b"tEXt" | b"iTXt" | b"zTXt" | b"eXIf" | b"tIME");
        if strip {
            let name = String::from_utf8_lossy(kind).into_owned();
            found.push(format!("PNG {name}"));
            stripped_bytes += chunk_end - i;
        } else {
            out.extend_from_slice(&data[i..chunk_end]);
        }
        i = chunk_end;
        if kind == b"IEND" {
            break;
        }
    }

    Ok((found, stripped_bytes, out))
}

impl std::fmt::Display for MetadataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ApprovalRequired => write!(
                f,
                "approval required: mouse click on the Soul Contract card is required"
            ),
            Self::WouldOverwriteOriginal => write!(
                f,
                "refused: destination must not overwrite the original file"
            ),
            Self::DestinationExists(p) => write!(
                f,
                "refused: destination {} already exists and will not be overwritten",
                p.display()
            ),
            Self::Unsupported(s) => write!(f, "unsupported file format or missing tool: {s}"),
            Self::InvalidFile { format, detail } => write!(f, "invalid {format} data: {detail}"),
            Self::Io(e) => write!(f, "I/O error: {e}"),
        }
    }
}

impl std::error::Error for MetadataError {}

impl From<std::io::Error> for MetadataError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Refuses symlinks, same-file/hard-link destinations, and any existing destination.
fn validate_source_and_destination(source: &Path, dst: &Path) -> Result<(), MetadataError> {
    if dst == source {
        return Err(MetadataError::WouldOverwriteOriginal);
    }
    refuse_symlink(source)?;
    refuse_symlink(dst)?;
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            refuse_symlink(parent)?;
        }
    }
    if let Ok(dst_meta) = std::fs::symlink_metadata(dst) {
        if dst_meta.file_type().is_symlink() {
            return Err(MetadataError::Unsupported(format!(
                "{} is a symlink; symlinks are never followed",
                dst.display()
            )));
        }
        #[cfg(unix)]
        if let Ok(src_meta) = std::fs::symlink_metadata(source) {
            use std::os::unix::fs::MetadataExt;
            if src_meta.dev() == dst_meta.dev() && src_meta.ino() == dst_meta.ino() {
                return Err(MetadataError::WouldOverwriteOriginal);
            }
        }
        #[cfg(not(unix))]
        if let (Ok(sc), Ok(dc)) = (std::fs::canonicalize(source), std::fs::canonicalize(dst)) {
            if sc == dc {
                return Err(MetadataError::WouldOverwriteOriginal);
            }
        }
        return Err(MetadataError::DestinationExists(dst.to_path_buf()));
    }
    if let (Ok(src_c), Some(parent), Some(name)) =
        (std::fs::canonicalize(source), dst.parent(), dst.file_name())
    {
        let parent_dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        if let Ok(parent_c) = std::fs::canonicalize(parent_dir) {
            if parent_c.join(name) == src_c {
                return Err(MetadataError::WouldOverwriteOriginal);
            }
        }
    }
    Ok(())
}

/// Writes `bytes` to an exclusively created temp file in `dst`'s folder, then
/// publishes it to `dst` via `hard_link` so an existing destination is never overwritten.
fn write_exclusive_no_overwrite(dst: &Path, bytes: &[u8]) -> Result<(), MetadataError> {
    let parent = dst
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    refuse_symlink(parent)?;
    refuse_symlink(dst)?;

    let seq = META_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let stem = dst
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("cleaned");
    let tmp = parent.join(format!(
        ".{stem}.{}.{}.lillith-meta.tmp",
        std::process::id(),
        seq
    ));

    let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    if let Err(e) = f.write_all(bytes).and_then(|()| f.flush()) {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(MetadataError::Io(e));
    }
    drop(f);

    match std::fs::hard_link(&tmp, dst) {
        Ok(()) => {
            let _ = std::fs::remove_file(&tmp);
            Ok(())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                Err(MetadataError::DestinationExists(dst.to_path_buf()))
            } else {
                Err(MetadataError::Io(e))
            }
        }
    }
}

/// Refuses a path that is itself a symlink (never follows links).
fn refuse_symlink(path: &Path) -> Result<(), MetadataError> {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(MetadataError::Unsupported(format!(
                "{} is a symlink; symlinks are never followed",
                path.display()
            )));
        }
    }
    Ok(())
}
