mod files;
mod secret;
mod terminal;

use qoltanba::{
    site,
    text::{self, SignedMessage},
    Prover, SignedAddress, Verifier, Wallet,
};
use std::{
    collections::HashMap,
    io::{IsTerminal, Read, Write},
    path::Path,
    process::ExitCode,
};
use zcash_protocol::consensus::NetworkType;
use zeroize::{Zeroize, Zeroizing};

const USAGE: &str = "\
Sign messages with a shielded Zcash address. Experimental, not audited.

  qoltanba new [--out FILE]
      Create a throwaway test wallet and write its recovery phrase.

  qoltanba address [--phrase FILE] [--index N | --site HOST [--site-version 1|2]] [--network main|test|regtest] [--account N]
      Show an address of the wallet. --site gives the wallet's own address for one website.

  qoltanba sign [--phrase FILE] (--message TEXT | --message-file FILE) [--out FILE]
                [--address ADDRESS | --index N | --site HOST [--site-version 1|2]] [--network main|test|regtest] [--account N]
      Sign-in messages require --site matching the first line and the Domain line. Check the host yourself.
      Site addresses default to v2. Use --site-version 1 only to recover a legacy account.

  qoltanba verify FILE
      Check a signed message.

The recovery phrase is never an argument, because the shell would keep it in its history. Without --phrase
the program asks for it, and the words do not show while you type. --phrase FILE reads it from a file,
--phrase - from standard input. A message that looks like a recovery phrase is never signed.

FILE can be - for standard input or output. Files are never overwritten, and the files this program
writes can be opened only by you. The network is test unless you say otherwise.

Exit codes: 0 done or VALID, 1 failed or INVALID, 2 a mistake in the command line.";

/// What each command accepts. A misspelled option must not be ignored.
const OPTIONS: [(&str, &[&str]); 4] = [
    ("new", &["out"]),
    ("address", &["phrase", "index", "site", "site-version", "network", "account"]),
    (
        "sign",
        &["phrase", "message", "message-file", "out", "address", "index", "site", "site-version", "network", "account"],
    ),
    ("verify", &[]),
];

/// Why the program stops. The exit code tells a script which one it was.
pub enum Failure {
    /// The command line is wrong: exit code 2.
    Usage(String),
    /// The command could not do its job, or the signature is not valid: exit code 1.
    Failed(String),
}

fn usage(text: impl Into<String>) -> Failure {
    Failure::Usage(text.into())
}

fn failed(error: qoltanba::Error) -> Failure {
    Failure::Failed(error.to_string())
}

/// A text file: a message or a signed text.
fn read_text(path: &str) -> Result<String, Failure> {
    let mut bytes = Vec::new();
    if path == "-" {
        std::io::stdin().read_to_end(&mut bytes).map_err(|e| Failure::Failed(format!("standard input: {e}")))?;
    } else {
        bytes = std::fs::read(path).map_err(|e| Failure::Failed(format!("{path}: {e}")))?;
    }
    decode(&bytes).ok_or_else(|| Failure::Failed(format!("{path}: the file is not UTF-8 or UTF-16 text")))
}

/// UTF-8 with or without a byte order mark, or UTF-16 with one: Windows PowerShell 5.1 writes UTF-16LE with `>`,
/// and `Out-File -Encoding BigEndianUnicode` UTF-16BE. The bytes may be a recovery phrase, so the intermediate
/// copies made here are overwritten.
pub fn decode(bytes: &[u8]) -> Option<String> {
    let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
        let (pairs, odd) = rest.as_chunks::<2>();
        if !odd.is_empty() {
            return None;
        }
        let units = Zeroizing::new(pairs.iter().map(|pair| unit(*pair)).collect::<Vec<u16>>());
        String::from_utf16(&units).ok()
    };
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return utf16(rest, u16::from_le_bytes);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return utf16(rest, u16::from_be_bytes);
    }
    match String::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes).to_vec()) {
        Ok(text) => Some(text),
        Err(error) => {
            error.into_bytes().zeroize();
            None
        }
    }
}

/// Prints to standard output. A reader that went away early (`| Select-Object -First 1`) is not an error.
fn emit(text: &str) -> Result<(), Failure> {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => Err(Failure::Failed(format!("standard output: {e}"))),
        _ => Ok(()),
    }
}

/// Writes to a new file that only this user can open, or to standard output. Never over an existing file: it
/// could be a recovery phrase.
fn write(path: Option<&String>, text: &str) -> Result<(), Failure> {
    let Some(path) = path.filter(|p| *p != "-") else {
        return emit(text);
    };
    let mut file = files::create_private(Path::new(path)).map_err(|e| Failure::Failed(format!("{path}: {e}")))?;
    if let Err(e) = file.write_all(text.as_bytes()).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(Failure::Failed(format!("{path}: {e}")));
    }
    eprintln!("Saved to {path}.");
    Ok(())
}

/// True if both names lead to the same existing file.
fn same_file(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// A sign-in text names its site again in a line `Domain: HOST`, and may name a network: the server checks
/// those, so they must agree with --site and with the network the signature is made for, like the browser does.
fn check_sign_in_lines(message: &str, host: &str, network: NetworkType) -> Result<(), Failure> {
    let refuse = |text: String| Err(Failure::Failed(text));
    match site::sign_in_field(message, "Domain")[..] {
        [] => return refuse("this sign-in text has no line \"Domain: HOST\"".into()),
        [domain] if !domain.eq_ignore_ascii_case(host) => {
            return refuse(format!(
                "the Domain line of this text names {}, not {}",
                text::reveal(domain),
                text::reveal(host)
            ));
        }
        [_] => {}
        _ => return refuse("this sign-in text has more than one Domain line".into()),
    }
    let expected = qoltanba::address::network_name(network);
    match site::sign_in_field(message, "Network")[..] {
        [] => Ok(()),
        [named] if named == expected => Ok(()),
        [named] => refuse(format!(
            "this text is for the network {}, but the signature would be for the network {expected}",
            text::reveal(named)
        )),
        _ => refuse("this sign-in text has more than one Network line".into()),
    }
}

fn run() -> Result<(), Failure> {
    let mut args = Vec::new();
    for arg in std::env::args_os().skip(1) {
        args.push(arg.into_string().map_err(|_| usage("an argument is not valid Unicode text"))?);
    }
    let command = args.first().map(String::as_str).unwrap_or("help");
    let Some((_, allowed)) = OPTIONS.iter().find(|(name, _)| *name == command) else {
        if matches!(command, "help" | "--help" | "-h") {
            return emit(&format!("{USAGE}\n"));
        }
        eprintln!("{USAGE}\n");
        return Err(usage(format!("unknown command: {}", text::reveal(command))));
    };
    let mut options = HashMap::new();
    let mut rest = args.iter().skip(1);
    let mut positional = Vec::new();
    while let Some(arg) = rest.next() {
        match arg.strip_prefix("--") {
            Some(name) if allowed.contains(&name) => {
                let value = rest.next().ok_or_else(|| usage(format!("--{name} needs a value")))?;
                if options.insert(name.to_owned(), value.clone()).is_some() {
                    return Err(usage(format!("--{name} is given twice")));
                }
            }
            Some(name) => return Err(usage(format!("{command} has no option --{}", text::reveal(name)))),
            None => positional.push(arg.clone()),
        }
    }
    if let Some(phrase) = options.get("phrase") {
        if secret::given_as_argument(phrase) {
            return Err(secret::refuse_argument());
        }
    }
    if let Some(extra) = positional.get(usize::from(command == "verify")) {
        return Err(usage(format!("{command} does not understand: {}", text::reveal(extra))));
    }
    let number = |name: &str| match options.get(name) {
        Some(value) => value.parse::<u32>().map_err(|_| usage(format!("--{name} must be a whole number"))),
        None => Ok(0),
    };
    let network = match options.get("network").map(String::as_str).unwrap_or("test") {
        "main" => NetworkType::Main,
        "test" => NetworkType::Test,
        "regtest" => NetworkType::Regtest,
        other => return Err(usage(format!("unknown network {}: use main, test or regtest", text::reveal(other)))),
    };
    if ["address", "index", "site"].iter().filter(|name| options.contains_key(**name)).count() > 1 {
        return Err(usage("choose one of --address, --index and --site"));
    }
    let account = number("account")?;
    if account >= 1 << 31 {
        return Err(usage(format!("--account: {}", qoltanba::Error::Account)));
    }
    let index = match (options.get("site"), options.get("site-version").map(String::as_str)) {
        (Some(host), _)
            if host.is_empty()
                || !host.is_ascii()
                || host.contains(['/', '@', '?', '#', '\\'])
                || host.contains(char::is_whitespace) =>
        {
            return Err(usage("--site requires a browser host, not a URL"));
        }
        (Some(host), Some("1")) => site::address_index(host).into(),
        (Some(host), Some("2") | None) => site::site_index(host),
        (None, None) => number("index")?.into(),
        _ => return Err(usage("--site-version requires --site and must be 1 or 2")),
    };
    let phrase_option = options.get("phrase").map(String::as_str);
    if phrase_option == Some("-") && options.get("message-file").map(String::as_str) == Some("-") {
        return Err(usage("--phrase and --message-file cannot both read standard input"));
    }
    // The phrase is read last, after every other mistake had its chance to stop the program.
    let wallet = |network| -> Result<Wallet, Failure> {
        let phrase = secret::read(phrase_option)?;
        Wallet::from_phrase(&phrase, network, account).map_err(failed)
    };

    match command {
        "new" => {
            let mnemonic = bip0039::Mnemonic::<bip0039::English>::generate(bip0039::WordCount::Words24);
            let phrase = Zeroizing::new(format!("{}\n", mnemonic.phrase()));
            match options.get("out").filter(|path| *path != "-") {
                Some(path) => {
                    if files::inside_git_repository(Path::new(path)) {
                        eprintln!(
                            "warning: {path} is inside a git repository. Check that git ignores it before you commit."
                        );
                    }
                    write(Some(path), &phrase)?;
                }
                None => {
                    if std::io::stdout().is_terminal() {
                        eprintln!(
                            "The phrase is on the screen now: anyone who sees it or the terminal history can use it."
                        );
                    }
                    emit(&phrase)?;
                }
            }
            eprintln!("This is a test wallet. Anyone who sees the phrase can use it: do not send real money.");
        }
        "address" => {
            let address = wallet(network)?.address_at(network, index);
            emit(&format!("{address}\n"))?;
        }
        "sign" => {
            let message = match (options.get("message"), options.get("message-file")) {
                (Some(text), None) => text.clone(),
                (None, Some(path)) => {
                    if phrase_option.is_some_and(|phrase| same_file(path, phrase)) {
                        return Err(Failure::Failed(
                            "the message file is the phrase file. A signed message is public.".into(),
                        ));
                    }
                    read_text(path)?
                }
                _ => return Err(usage("give the message with --message or --message-file")),
            };
            let message = SignedMessage::normalize(&message);
            SignedMessage::check_before_signing(&message).map_err(|e| {
                Failure::Failed(match e {
                    qoltanba::Error::RecoveryPhrase => "the message looks like a recovery phrase (twelve or more \
                        words of the BIP 39 list). A signed message is public: sign something else."
                        .into(),
                    _ => "the message contains a marker line, -----BEGIN ZCASH or -----END ZCASH".into(),
                })
            })?;
            match (site::sign_in_site(&message), options.get("site")) {
                (Some(asks), Some(host)) if !asks.eq_ignore_ascii_case(host) => {
                    return Err(Failure::Failed(format!(
                        "this text signs you in to {}, not to {}",
                        text::reveal(asks),
                        text::reveal(host)
                    )));
                }
                (Some(_), None) => return Err(usage("signing a login requires --site HOST; check the host yourself")),
                (Some(asks), Some(host)) => {
                    // --site excludes --address, so the signature is for the address --network selects.
                    check_sign_in_lines(&message, host, network)?;
                    eprintln!("This text signs you in to {}.", text::reveal(asks));
                }
                _ => {}
            }
            let (wallet, address) = match options.get("address") {
                Some(text) => {
                    let address = SignedAddress::parse(text).map_err(failed)?;
                    if options.contains_key("network") && address.network != network {
                        return Err(Failure::Failed(format!(
                            "the address belongs to the network {}",
                            address.network_name()
                        )));
                    }
                    (wallet(address.network)?, address)
                }
                None => {
                    let wallet = wallet(network)?;
                    let address = SignedAddress::parse(&wallet.address_at(network, index)).map_err(failed)?;
                    (wallet, address)
                }
            };
            let signature = Prover::new().sign(&wallet, &address, message.as_bytes()).map_err(failed)?;
            write(options.get("out"), &SignedMessage { address: address.text, message, signature }.encode())?;
        }
        "verify" => {
            let path = positional.first().ok_or_else(|| usage("which file? example: qoltanba verify signed.txt"))?;
            let invalid = |e: qoltanba::Error| Failure::Failed(format!("INVALID  {e}"));
            let signed = SignedMessage::decode(&read_text(path)?).map_err(invalid)?;
            let address = SignedAddress::parse(&signed.address).map_err(invalid)?;
            Verifier::new().verify(&address, signed.message.as_bytes(), &signed.signature).map_err(invalid)?;
            let mut report = format!(
                "VALID  signature verified for the Orchard receiver\naddress: {} ({})\n",
                address.text,
                address.network_name()
            );
            if !address.unproven.is_empty() {
                report += &format!("note: the {} part of the address is not proven\n", address.unproven.join(" and "));
            }
            let hidden: Vec<String> =
                text::hidden_characters(&signed.message).into_iter().map(text::code_point).collect();
            if !hidden.is_empty() {
                report += &format!(
                    "warning: the message has characters that do not show, or that change the order of the text: \
                     {}. Below they are written as <U+...>.\n",
                    hidden.join(", ")
                );
            }
            report += &format!("message: {}\n", text::reveal(&signed.message));
            emit(&report)?;
        }
        _ => unreachable!("listed in OPTIONS"),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Failed(message)) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
        Err(Failure::Usage(message)) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_files_windows_writes() {
        let text = "Бұл мекенжай менікі 🙂";
        let utf16: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let utf16be: Vec<u8> = text.encode_utf16().flat_map(u16::to_be_bytes).collect();
        assert_eq!(decode(text.as_bytes()).as_deref(), Some(text));
        assert_eq!(decode(&[&[0xef, 0xbb, 0xbf], text.as_bytes()].concat()).as_deref(), Some(text));
        assert_eq!(decode(&[&[0xff, 0xfe], &utf16[..]].concat()).as_deref(), Some(text));
        assert_eq!(decode(&[&[0xfe, 0xff], &utf16be[..]].concat()).as_deref(), Some(text));
        // cp1251, the old Russian encoding: refused instead of signing question marks.
        assert_eq!(decode(&[0xcf, 0xf0, 0xe8]), None);
        // Half a UTF-16 unit is damage, not a character.
        assert_eq!(decode(&[&[0xff, 0xfe], &utf16[..], &[0x41]].concat()), None);
    }

    #[test]
    fn a_message_cannot_repaint_the_terminal() {
        let shown = text::reveal("a\u{1b}[2Kb\r\nc\u{202E}d");
        assert_eq!(shown, "a<U+001B>[2Kb<U+000D>\nc<U+202E>d");
        assert!(shown.chars().all(|c| !c.is_control() || c == '\n'));
    }
}
