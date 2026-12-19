//! Where the recovery phrase comes from. It is never taken from an argument, never repeated in an error
//! message, and the copies made here are overwritten once the wallet is derived from them.
use crate::{decode, files, terminal, Failure};
use std::{
    io::{IsTerminal, Read},
    path::Path,
};
use zeroize::Zeroizing;

/// A phrase file larger than this is something else.
const LIMIT: u64 = 4096;

const AS_ARGUMENT: &str = "--phrase takes the name of a file, not the phrase itself. Words typed on a command \
line can stay in the shell history: if this phrase guards real money, move the money to a new wallet. To type \
the phrase without showing it, leave out --phrase.";

/// The value of `--phrase`: `None` asks at the terminal, `-` reads standard input (or asks, if that is the
/// terminal), anything else is a file.
pub fn read(option: Option<&str>) -> Result<Zeroizing<String>, Failure> {
    match option {
        None | Some("-") if std::io::stdin().is_terminal() => ask(),
        None => Err(Failure::Usage(
            "--phrase is missing, and there is no terminal to type the phrase into. Give --phrase FILE, or \
             --phrase - to read it from standard input."
                .into(),
        )),
        Some("-") => from_stdin(),
        Some(path) => from_file(Path::new(path)),
    }
}

/// True if the value of `--phrase` is not a file but, most likely, the phrase itself.
pub fn given_as_argument(value: &str) -> bool {
    use bip0039::{English, Language};
    let words = value.split_whitespace().filter(|word| English::index_of(&word.to_lowercase()).is_some()).count();
    value != "-" && !Path::new(value).exists() && (words >= 2 || qoltanba::text::looks_like_recovery_phrase(value))
}

pub fn refuse_argument() -> Failure {
    Failure::Usage(AS_ARGUMENT.into())
}

fn ask() -> Result<Zeroizing<String>, Failure> {
    terminal::read_hidden("Recovery phrase (it does not show while you type): ")
        .map_err(|e| Failure::Failed(format!("could not read the phrase from the terminal: {e}")))
}

fn from_stdin() -> Result<Zeroizing<String>, Failure> {
    // The capacity is never reached, so the buffer is never moved and left behind unerased.
    let mut bytes = Zeroizing::new(Vec::with_capacity(LIMIT as usize + 2));
    std::io::stdin()
        .lock()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Failure::Failed(format!("cannot read the phrase from standard input: {e}")))?;
    if bytes.len() as u64 > LIMIT {
        return Err(Failure::Failed("standard input is longer than a recovery phrase can be".into()));
    }
    text(&bytes)
}

fn from_file(path: &Path) -> Result<Zeroizing<String>, Failure> {
    // The path is never repeated: it might be the phrase itself in a form `given_as_argument` misses.
    let cannot = |e: std::io::Error| Failure::Failed(format!("cannot read the phrase file: {e}"));
    let metadata = std::fs::metadata(path).map_err(cannot)?;
    if !metadata.is_file() {
        return Err(Failure::Failed("the phrase file is not a file".into()));
    }
    if metadata.len() > LIMIT {
        return Err(Failure::Failed("the phrase file is larger than a recovery phrase can be".into()));
    }
    match files::other_readers(path) {
        Ok(readers) if !readers.is_empty() => eprintln!(
            "warning: other accounts on this computer can read the phrase file: {}. Type the phrase instead \
             (leave out --phrase), or keep the file where only you can open it{}.",
            readers.join(", "),
            if cfg!(unix) { " (chmod 600)" } else { "" }
        ),
        Ok(_) => {}
        Err(e) => eprintln!("warning: could not check who can read the phrase file: {e}"),
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(LIMIT as usize + 2));
    std::fs::File::open(path).and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes)).map_err(cannot)?;
    text(&bytes)
}

fn text(bytes: &[u8]) -> Result<Zeroizing<String>, Failure> {
    decode(bytes).map(Zeroizing::new).ok_or_else(|| Failure::Failed("the phrase is not UTF-8 or UTF-16 text".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_in_place_of_a_file_name_is_recognised() {
        let fixture = bip0039::Mnemonic::<bip0039::English>::from_entropy(&[0; 16]).unwrap();
        assert!(given_as_argument(fixture.phrase()));
        assert!(given_as_argument("abandon ability"));
        assert!(!given_as_argument("phrase.txt"));
        assert!(!given_as_argument("C:\\My Files\\phrase.txt"));
        assert!(!given_as_argument("-"));
        // An existing file is a file, whatever its name.
        assert!(!given_as_argument(env!("CARGO_MANIFEST_DIR")));
    }
}
