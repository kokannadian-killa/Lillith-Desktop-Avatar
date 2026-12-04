//! The models the setup wizard can download for you (one click, see
//! [`crate::download`]). A small, hard-coded list of public Hugging Face
//! GGUF files, each pinned to one repo commit, with the exact byte size
//! and the sha256 of the file (the Git LFS `oid`), so a download is either
//! exactly this file or it is thrown away.
//!
//! Verified on 2026-12-04 against
//! `https://huggingface.co/api/models/<repo>/tree/<revision>` (path, size,
//! `lfs.oid`) and with an anonymous `curl -IL` + a `Range:` request on each
//! `resolve` URL (302 from huggingface.co to the HF CDN, `us.aws.cdn.hf.co`
//! at the time, then `206 Partial Content`, first bytes `GGUF`).
//!
//! Both are Eric Hartford's uncensored Dolphin 3.0 fine-tunes (no filter
//! layer is added by Lillith either), quantised by bartowski.

/// One downloadable GGUF.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CatalogModel {
    /// Short id (`lillith setup --download <id>`).
    pub id: &'static str,
    /// Human name for the wizard.
    pub name: &'static str,
    /// Hugging Face repo, `owner/name`.
    pub repo: &'static str,
    /// Full 40-hex commit of the repo the file is pinned to.
    pub revision: &'static str,
    /// File name in the repo (also the name it is saved as).
    pub file: &'static str,
    /// Exact size in bytes.
    pub size: u64,
    /// sha256 of the whole file, lowercase hex (the LFS oid).
    pub sha256: &'static str,
    /// Parameter count in billions (for the RAM hint).
    pub params_b: f64,
    /// One line for the wizard.
    pub blurb: &'static str,
}

impl CatalogModel {
    /// `https://huggingface.co/<repo>/resolve/<revision>/<file>`.
    pub fn url(&self) -> String {
        format!(
            "https://huggingface.co/{}/resolve/{}/{}",
            self.repo, self.revision, self.file
        )
    }

    /// Size in GB (10^9), one decimal, for labels.
    pub fn size_label(&self) -> String {
        format!("{:.1} GB", self.size as f64 / 1e9)
    }
}

/// Default: Dolphin 3.0 Llama 3.2 3B, Q4_K_M (~2.0 GB). Ko's laptop pick
/// (i5-7200U, 2 cores); same file name as
/// [`crate::scan::PREFERRED_3B_FILE`] (case aside), so the scanner and
/// picker rank it first once it is on disk.
pub const DOLPHIN_3B_Q4_K_M: CatalogModel = CatalogModel {
    id: "3b",
    name: "Dolphin 3.0 Llama 3.2 3B (Q4_K_M)",
    repo: "bartowski/Dolphin3.0-Llama3.2-3B-GGUF",
    revision: "ac6b1ee98e3864ebd5998216f800a07d74b166b5",
    file: "Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf",
    size: 2_019_382_400,
    sha256: "5d6d02eeefa1ab5dbf23f97afdf5c2c95ad3d946dc3b6e9ab72e6c1637d54177",
    params_b: 3.2,
    blurb: "recommended: fast on a 2-core laptop, uncensored",
};

/// Optional larger model: Dolphin 3.0 Llama 3.1 8B, Q4_K_M (~4.9 GB).
/// Smarter, about 2-3x slower on a laptop CPU; wants 8 GB+ free RAM.
pub const DOLPHIN_8B_Q4_K_M: CatalogModel = CatalogModel {
    id: "8b",
    name: "Dolphin 3.0 Llama 3.1 8B (Q4_K_M)",
    repo: "bartowski/Dolphin3.0-Llama3.1-8B-GGUF",
    revision: "a6274707ba8c5f12d4521eabbce1b318bb2f27f5",
    file: "Dolphin3.0-Llama3.1-8B-Q4_K_M.gguf",
    size: 4_920_749_472,
    sha256: "268390e07edd407ad93ea21a868b7ae995b5950e01cad0db9e1802ae5049d405",
    params_b: 8.0,
    blurb: "larger and smarter, slower; needs about 8 GB of free RAM",
};

/// Every downloadable model, default first.
pub const CATALOG: [CatalogModel; 2] = [DOLPHIN_3B_Q4_K_M, DOLPHIN_8B_Q4_K_M];

/// The default download.
pub const DEFAULT: CatalogModel = DOLPHIN_3B_Q4_K_M;

/// Looks a model up by [`CatalogModel::id`] or file name (case-insensitive).
pub fn find(id_or_file: &str) -> Option<&'static CatalogModel> {
    let k = id_or_file.trim();
    CATALOG
        .iter()
        .find(|m| m.id.eq_ignore_ascii_case(k) || m.file.eq_ignore_ascii_case(k))
}

/// Problems with a catalog entry (empty = fine). Used by the tests and
/// handy if someone edits the list by hand.
pub fn problems(m: &CatalogModel) -> Vec<String> {
    let mut v = Vec::new();
    let hex = |s: &str, n: usize| {
        s.len() == n
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    if !hex(m.revision, 40) {
        v.push(format!("{}: revision is not a 40-hex commit", m.id));
    }
    if !hex(m.sha256, 64) {
        v.push(format!("{}: sha256 is not 64 lowercase hex", m.id));
    }
    let safe = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    let mut parts = m.repo.split('/');
    let repo_ok = matches!((parts.next(), parts.next(), parts.next()), (Some(a), Some(b), None) if safe(a) && safe(b));
    if !repo_ok {
        v.push(format!("{}: repo must be owner/name", m.id));
    }
    if !safe(m.file) || !m.file.to_ascii_lowercase().ends_with(".gguf") || m.file.starts_with('.') {
        v.push(format!("{}: file must be a plain *.gguf name", m.id));
    }
    if m.size < 100 * 1024 * 1024 {
        v.push(format!("{}: size {} is implausibly small", m.id, m.size));
    }
    if !m.url().starts_with("https://huggingface.co/") {
        v.push(format!("{}: url is not on huggingface.co", m.id));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_entries_are_valid_and_unique() {
        for m in &CATALOG {
            assert!(problems(m).is_empty(), "{:?}", problems(m));
            #[cfg(feature = "download")]
            assert!(crate::download::HostPolicy::huggingface()
                .check(&m.url())
                .is_ok());
        }
        assert_ne!(CATALOG[0].id, CATALOG[1].id);
        assert_ne!(CATALOG[0].sha256, CATALOG[1].sha256);
        assert_eq!(DEFAULT, DOLPHIN_3B_Q4_K_M);
        assert!(DEFAULT
            .file
            .eq_ignore_ascii_case(crate::scan::PREFERRED_3B_FILE));
        assert_eq!(find("8B"), Some(&DOLPHIN_8B_Q4_K_M));
        assert_eq!(find("dolphin3.0-llama3.2-3b-q4_k_m.gguf"), Some(&DEFAULT));
        assert_eq!(find("nope"), None);
        assert_eq!(
            DEFAULT.url(),
            "https://huggingface.co/bartowski/Dolphin3.0-Llama3.2-3B-GGUF/resolve/ac6b1ee98e3864ebd5998216f800a07d74b166b5/Dolphin3.0-Llama3.2-3B-Q4_K_M.gguf"
        );
        for m in &CATALOG {
            assert!(crate::scan::is_uncensored_name(m.file), "{}", m.file);
            assert_eq!(
                crate::gguf::quant_from_filename(m.file).as_deref(),
                Some("Q4_K_M")
            );
        }
    }

    #[test]
    fn problems_catches_bad_entries() {
        let bad = CatalogModel {
            revision: "main",
            sha256: "ABC",
            repo: "x",
            file: "../evil.bin",
            size: 1,
            ..DEFAULT
        };
        assert_eq!(problems(&bad).len(), 5, "{:?}", problems(&bad));
    }
}
