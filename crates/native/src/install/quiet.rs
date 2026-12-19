//! Windows updates with no questions: an app already installed by its installer is updated by
//! running the new installer with that kind of installer's own silent switch, so a screen reader
//! user isn't walked through the same screens again. The installer reuses the folder and choices
//! from the first install. First installs, and installers of a kind not known here, keep their
//! screens.

use std::io::Read;
use std::path::Path;

/// The kinds of installer the launcher can update silently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A Windows Installer package (`.msi`).
    Msi,
    /// NVDA's own launcher. It is built with NSIS, but takes NVDA's options, not NSIS's.
    Nvda,
    /// Nullsoft Scriptable Install System.
    Nsis,
    /// Inno Setup.
    Inno,
}

impl Kind {
    /// The switches for an update with no questions and no restart of Windows.
    ///
    /// - MSI: `/passive` shows only a progress bar; Windows can still ask for permission to
    ///   install for everyone. `/norestart`: Windows is never restarted without asking.
    /// - NVDA: `--install` installs and starts the new copy, so speech comes back (NVDA User
    ///   Guide, Command Line Options).
    /// - NSIS: `/S`.
    /// - Inno Setup: `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-` (no windows, message boxes
    ///   answered with their default, no restart, no "This will install" prompt). Inno reuses the
    ///   first install's folder and its per-user or all-users choice by default.
    pub fn args(self) -> &'static [&'static str] {
        match self {
            Self::Msi => &["/passive", "/norestart"],
            Self::Nvda => &["--install"],
            Self::Nsis => &["/S"],
            Self::Inno => &["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/SP-"],
        }
    }
}

/// The kind of installer `file` is, when it can be updated silently. `repo` is the app's GitHub
/// `owner/repo`; `msi` is the downloaded file's kind. Otherwise the file is read for the marks
/// NSIS and Inno Setup leave in it.
pub fn kind(repo: &str, file: &Path, msi: bool) -> Option<Kind> {
    if msi {
        return Some(Kind::Msi);
    }
    if repo.eq_ignore_ascii_case("nvaccess/nvda") {
        return Some(Kind::Nvda);
    }
    let reader = std::fs::File::open(file).ok()?;
    find_marks(reader)
}

/// NSIS's first header carries "NullsoftInst"; Inno Setup's setup data starts with
/// "Inno Setup Setup Data". Both are stored as plain bytes after the program part of the file.
const NSIS: &[u8] = b"NullsoftInst";
const INNO: &[u8] = b"Inno Setup Setup Data";

/// Reads `reader` through once, in pieces, for the first installer mark.
fn find_marks(mut reader: impl Read) -> Option<Kind> {
    let keep = NSIS.len().max(INNO.len()) - 1;
    let mut buffer = vec![0u8; 1 << 20];
    let mut held = 0;
    loop {
        let n = reader.read(&mut buffer[held..]).ok()?;
        if n == 0 {
            return None;
        }
        let len = held + n;
        let nsis = find(&buffer[..len], NSIS);
        let inno = find(&buffer[..len], INNO);
        match (nsis, inno) {
            (Some(a), Some(b)) => return Some(if a < b { Kind::Nsis } else { Kind::Inno }),
            (Some(_), None) => return Some(Kind::Nsis),
            (None, Some(_)) => return Some(Kind::Inno),
            (None, None) => {}
        }
        // Keep the tail, so a mark split between two pieces is still found.
        let start = len.saturating_sub(keep);
        buffer.copy_within(start..len, 0);
        held = len - start;
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Whether an installer's exit code means it installed. MSI's 3010 and 1641 are "installed,
/// Windows needs a restart" (the restart is left to the person).
pub fn installed(code: Option<i32>) -> bool {
    matches!(code, Some(0 | 3010 | 1641))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks() {
        let mut nsis = vec![b'M', b'Z'];
        nsis.extend(vec![0u8; 5000]);
        nsis.extend(b"\xEF\xBE\xAD\xDENullsoftInst");
        assert_eq!(find_marks(&nsis[..]), Some(Kind::Nsis));
        let mut inno = vec![0u8; 3000];
        inno.extend(b"Inno Setup Setup Data (6.4.3)");
        assert_eq!(find_marks(&inno[..]), Some(Kind::Inno));
        assert_eq!(find_marks(&b"MZ plain program"[..]), None);
        assert_eq!(find_marks(&b""[..]), None);
    }

    #[test]
    fn mark_split_between_pieces() {
        // The mark straddles the 1 MiB read size.
        let mut data = vec![0u8; (1 << 20) - 5];
        data.extend(INNO);
        data.extend(vec![0u8; 100]);
        // A reader that hands over at most 1 MiB at a time, as a file would.
        struct Pieces<'a>(&'a [u8]);
        impl Read for Pieces<'_> {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                let n = out.len().min(self.0.len()).min(1 << 20);
                out[..n].copy_from_slice(&self.0[..n]);
                self.0 = &self.0[n..];
                Ok(n)
            }
        }
        assert_eq!(find_marks(Pieces(&data)), Some(Kind::Inno));
    }

    #[test]
    fn nvda_and_msi_by_what_they_are() {
        let missing = Path::new("/no/such/file.exe");
        assert_eq!(kind("nvaccess/nvda", missing, false), Some(Kind::Nvda));
        assert_eq!(kind("BlindCraftTeam/braillecraft", missing, true), Some(Kind::Msi));
        assert_eq!(kind("someone/app", missing, false), None);
        assert_eq!(Kind::Nvda.args(), ["--install"]);
    }

    #[test]
    fn exit_codes() {
        assert!(installed(Some(0)));
        assert!(installed(Some(3010)));
        assert!(!installed(Some(1602)));
        assert!(!installed(None));
    }
}
