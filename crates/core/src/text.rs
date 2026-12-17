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
