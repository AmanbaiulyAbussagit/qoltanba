//! The text form of a signed message, which people can paste into a chat or a form.
//!
//! ```text
//! -----BEGIN ZCASH SIGNED MESSAGE-----
//! I own this address.
//! -----BEGIN ZCASH ADDRESS SIGNATURE-----
//! Version: 1
//! Address: u1...
//!
//! <base64, 64 characters per line>
//! -----END ZCASH ADDRESS SIGNATURE-----
//! ```
use base64::{engine::general_purpose::STANDARD, Engine};

use crate::{AddressSignature, Error};

const BEGIN_MESSAGE: &str = "-----BEGIN ZCASH SIGNED MESSAGE-----";
const BEGIN_SIGNATURE: &str = "-----BEGIN ZCASH ADDRESS SIGNATURE-----";
const END_SIGNATURE: &str = "-----END ZCASH ADDRESS SIGNATURE-----";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedMessage {
    pub address: String,
    pub message: String,
    pub signature: AddressSignature,
}

impl SignedMessage {
    /// Windows line ends become `\n`, so copying the text through Notepad does not break the signature.
    /// Sign and verify the output of this function, never the raw input.
    pub fn normalize(message: &str) -> String {
        message.replace("\r\n", "\n").replace('\r', "\n").trim_end_matches('\n').to_owned()
    }

    /// A message must not contain a marker line: it could hide a second signature block.
    pub fn check(message: &str) -> Result<(), Error> {
        let has_marker = message.lines().any(|line| {
            let line = line.trim();
            line.starts_with("-----BEGIN ZCASH") || line.starts_with("-----END ZCASH")
        });
        if has_marker {
            Err(Error::Format)
        } else {
            Ok(())
        }
    }

    /// What a signer checks before signing `message` (already normalized): `check`, and that the message is not
    /// a recovery phrase. The signed text shows the message to everyone, so signing a phrase would publish it.
    /// A verifier does not apply the second rule.
    pub fn check_before_signing(message: &str) -> Result<(), Error> {
        Self::check(message)?;
        if looks_like_recovery_phrase(message) {
            return Err(Error::RecoveryPhrase);
        }
        Ok(())
    }

    pub fn encode(&self) -> String {
        let body = STANDARD.encode(self.signature.to_bytes());
        let lines: Vec<&str> =
            body.as_bytes().chunks(64).map(|line| std::str::from_utf8(line).expect("base64 is ASCII")).collect();
        format!(
            "{BEGIN_MESSAGE}\n{}\n{BEGIN_SIGNATURE}\nVersion: 1\nAddress: {}\n\n{}\n{END_SIGNATURE}\n",
            self.message,
            self.address,
            lines.join("\n")
        )
    }

    pub fn decode(text: &str) -> Result<Self, Error> {
        let text = text.replace("\r\n", "\n");
        let start = text.find(BEGIN_MESSAGE).ok_or(Error::Format)? + BEGIN_MESSAGE.len();
        let rest = text[start..].strip_prefix('\n').ok_or(Error::Format)?;
        let (message, rest) = rest.split_once(&format!("\n{BEGIN_SIGNATURE}\n")).ok_or(Error::Format)?;
        let (block, _) = rest.split_once(END_SIGNATURE).ok_or(Error::Format)?;
        let (headers, body) = block.split_once("\n\n").ok_or(Error::Format)?;
        // Exactly these two lines: a second address or an unknown header could make two programs read
        // the same text differently.
        let address = headers.strip_prefix("Version: 1\nAddress: ").ok_or(Error::Format)?;
        if address.contains(char::is_whitespace) {
            return Err(Error::Format);
        }
        let address = address.to_owned();
        let body: String = body.split_whitespace().collect();
        let bytes = STANDARD.decode(body).map_err(|_| Error::Format)?;
        Self::check(message)?;
        Ok(Self { address, message: message.to_owned(), signature: AddressSignature::from_bytes(&bytes)? })
    }
}

/// Twelve or more words in a row from the BIP 39 English list, the list of Zcash recovery phrases. Numbers and
/// punctuation between the words ("1. abandon, 2. ability") do not end the run; any other word does.
pub fn looks_like_recovery_phrase(text: &str) -> bool {
    use bip0039::{English, Language};
    let mut run = 0;
    for word in text.split(|c: char| !c.is_alphabetic()).filter(|word| !word.is_empty()) {
        run = if English::index_of(&word.to_lowercase()).is_some() { run + 1 } else { 0 };
        if run >= 12 {
            return true;
        }
    }
    false
}

/// A character that a reader does not see, or that changes the order in which the text around it is shown.
///
/// A signature covers these characters like any other, but a person who reads the message does not know they
/// are there: a right-to-left override makes "pay 100" look like "pay 001", and a zero width space makes two
/// different texts look the same. Programs that show a verified message reveal them. Line feeds and tabs are
/// ordinary. The two variation selectors that emoji use (U+FE0E, U+FE0F) are not counted; the zero width joiner
/// is, although emoji sequences use it too.
pub fn is_hidden(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t')
        || matches!(
            c,
            '\u{00AD}' // soft hyphen
            | '\u{034F}' // combining grapheme joiner
            | '\u{061C}' // Arabic letter mark
            | '\u{115F}' | '\u{1160}' | '\u{3164}' | '\u{FFA0}' // Hangul fillers
            | '\u{17B4}' | '\u{17B5}' // Khmer inherent vowels
            | '\u{180B}'..='\u{180F}' // Mongolian variation selectors and vowel separator
            | '\u{200B}'..='\u{200F}' // zero width space, non-joiner, joiner; direction marks
            | '\u{2028}' | '\u{2029}' // line and paragraph separators: some programs break the line, others do not
            | '\u{202A}'..='\u{202E}' // direction embeddings and overrides
            | '\u{2060}'..='\u{206F}' // word joiner, invisible operators, direction isolates
            | '\u{FE00}'..='\u{FE0D}' // variation selectors
            | '\u{FEFF}' // zero width no-break space
            | '\u{FFF9}'..='\u{FFFB}' // interlinear annotation
            | '\u{1BCA0}'..='\u{1BCA3}' // shorthand format controls
            | '\u{1D173}'..='\u{1D17A}' // musical format controls
            | '\u{E0000}'..='\u{E0FFF}' // tags and supplementary variation selectors
        )
}

/// The hidden characters of `message`, each once, in the order of their first appearance.
pub fn hidden_characters(message: &str) -> Vec<char> {
    let mut found = Vec::new();
    for c in message.chars().filter(|c| is_hidden(*c)) {
        if !found.contains(&c) {
            found.push(c);
        }
    }
    found
}

/// `U+202E`: how a hidden character is named.
pub fn code_point(c: char) -> String {
    format!("U+{:04X}", u32::from(c))
}

/// The message with every hidden character replaced by its name in angle brackets, `<U+202E>`. The result
/// contains no control character except line feeds and tabs, so it is safe to print in a terminal.
pub fn reveal(message: &str) -> String {
    let mut out = String::with_capacity(message.len());
    for c in message.chars() {
        if is_hidden(c) {
            out.push('<');
            out.push_str(&code_point(c));
            out.push('>');
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // Published BIP-39 conformance input, derived only during tests.
    fn fixture() -> &'static str {
        static VALUE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
            bip0039::Mnemonic::<bip0039::English>::from_entropy(&[0; 16]).unwrap().phrase().to_owned()
        });
        VALUE.as_str()
    }

    #[test]
    fn a_recovery_phrase_is_recognised_in_any_layout() {
        assert!(looks_like_recovery_phrase(fixture()));
        assert!(looks_like_recovery_phrase(&fixture().to_uppercase()));
        let numbered: Vec<String> = fixture().split(' ').enumerate().map(|(i, w)| format!("{}. {w},", i + 1)).collect();
        assert!(looks_like_recovery_phrase(&numbered.join("\n")));
        assert!(looks_like_recovery_phrase(&format!("My seed:\n{}\nthanks", fixture())));
        // A wrong checksum or a mistyped last word still gives most of the phrase away.
        assert!(looks_like_recovery_phrase(&fixture().replace("about", "abandon")));
        assert_eq!(SignedMessage::check_before_signing(fixture()), Err(Error::RecoveryPhrase));
    }

    #[test]
    fn ordinary_messages_are_not_phrases() {
        let eleven = fixture().rsplit_once(' ').unwrap().0;
        assert!(!looks_like_recovery_phrase(eleven));
        // A word outside the list in the middle breaks the run.
        assert!(!looks_like_recovery_phrase(&fixture().replacen("abandon", "zcash", 6)));
        for message in [
            "I own this address.",
            "Бұл мекенжай менікі.\n\n这是我的地址 🙂",
            "",
            "forum.example wants you to sign in with your Zcash address.\n\nSigning costs nothing and moves no \
             money. Sign only if you opened forum.example yourself.\n\nDomain: forum.example\nNetwork: test\nNonce: \
             q3ZxVb_1Lm2PdKsYtR9wAa\nIssued At: 2026-12-19T10:00:00.000Z\nExpires At: 2026-12-19T10:05:00.000Z",
        ] {
            assert!(!looks_like_recovery_phrase(message), "{message}");
            assert_eq!(SignedMessage::check_before_signing(message), Ok(()));
        }
    }

    #[test]
    fn hidden_characters_are_found_and_revealed() {
        let message = "pay \u{202E}001\u{202C} to\u{200B}day\u{1b}[2K\r\n\u{E0041}ok\tfine";
        assert_eq!(hidden_characters(message), ['\u{202E}', '\u{202C}', '\u{200B}', '\u{1b}', '\r', '\u{E0041}']);
        let shown = reveal(message);
        assert_eq!(shown, "pay <U+202E>001<U+202C> to<U+200B>day<U+001B>[2K<U+000D>\n<U+E0041>ok\tfine");
        assert!(shown.chars().all(|c| !c.is_control() || c == '\n' || c == '\t'));
        assert!(hidden_characters(&shown).is_empty());
        // Ordinary text in any script, and emoji with their presentation selector, are left alone.
        let plain = "Бұл мекенжай менікі.\n这是我的地址 🙂 ❤\u{FE0F}";
        assert!(hidden_characters(plain).is_empty());
        assert_eq!(reveal(plain), plain);
    }
}
