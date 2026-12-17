use qoltanba::{site, text::SignedMessage, Prover, SignedAddress, Verifier, Wallet};
use std::{collections::HashMap, io::Read, process::ExitCode};
use zcash_protocol::consensus::NetworkType;

const USAGE: &str = "\
Sign messages with a shielded Zcash address. Experimental, not audited.

  qoltanba new [--out FILE]
      Create a throwaway test wallet and write its recovery phrase.

  qoltanba address --phrase FILE [--index N | --site HOST] [--network main|test|regtest] [--account N]
      Show an address of the wallet. --site gives the wallet's own address for one website.

  qoltanba sign --phrase FILE (--message TEXT | --message-file FILE) [--out FILE]
                (--address ADDRESS | --index N | --site HOST) [--network main|test|regtest] [--account N]
      Sign a message. With --site, a text that signs in to any other website is refused.

  qoltanba verify FILE
      Check a signed message.

FILE can be - for standard input or output. The recovery phrase is only ever read from a file, so it does
not stay in the shell history. The network is test unless you say otherwise.";

/// What each command accepts. A misspelled option must not be ignored.
const OPTIONS: [(&str, &[&str]); 4] = [
    ("new", &["out"]),
    ("address", &["phrase", "index", "site", "network", "account"]),
    ("sign", &["phrase", "message", "message-file", "out", "address", "index", "site", "network", "account"]),
    ("verify", &[]),
];

fn read(path: &str) -> Result<String, String> {
    let mut bytes = Vec::new();
    if path == "-" {
        std::io::stdin().read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    } else {
        bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    }
    decode(&bytes).ok_or(format!("{path}: the file is not UTF-8 text"))
}

/// UTF-8 with or without a byte order mark, or the UTF-16 that `>` writes in Windows PowerShell 5.1.
fn decode(bytes: &[u8]) -> Option<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest.chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect();
        return String::from_utf16(&units).ok();
    }
    String::from_utf8(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes).to_vec()).ok()
}

/// Writes to the file, or to standard output. Never over an existing file: it could be a recovery phrase.
fn write(path: Option<&String>, text: &str) -> Result<(), String> {
    let Some(path) = path.filter(|p| *p != "-") else {
        print!("{text}");
        return Ok(());
    };
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // Other users of the computer cannot read it, for the same reason. On Windows the folder decides that.
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).and_then(|mut file| file.write_all(text.as_bytes())).map_err(|e| format!("{path}: {e}"))?;
    eprintln!("Saved to {path}.");
    Ok(())
}

/// A signed text comes from a stranger: without control characters it cannot repaint the terminal.
fn printable(text: &str) -> String {
    text.chars().map(|c| if c.is_control() && c != '\n' && c != '\t' { '\u{fffd}' } else { c }).collect()
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("help");
    let Some((_, allowed)) = OPTIONS.iter().find(|(name, _)| *name == command) else {
        println!("{USAGE}");
        return if matches!(command, "help" | "--help" | "-h") { Ok(()) } else { Err("unknown command".into()) };
    };
    let mut options = HashMap::new();
    let mut rest = args.iter().skip(1);
    let mut positional = Vec::new();
    while let Some(arg) = rest.next() {
        match arg.strip_prefix("--") {
            Some(name) if allowed.contains(&name) => {
                options.insert(name.to_owned(), rest.next().ok_or(format!("--{name} needs a value"))?.clone());
            }
            Some(name) => return Err(format!("{command} has no option --{name}")),
            None => positional.push(arg.clone()),
        }
    }
    if let Some(extra) = positional.get(usize::from(command == "verify")) {
        return Err(format!("{command} does not understand: {extra}"));
    }
    let need = |name: &str| options.get(name).cloned().ok_or(format!("--{name} is missing"));
    let number = |name: &str| match options.get(name) {
        Some(value) => value.parse::<u32>().map_err(|_| format!("--{name} must be a number")),
        None => Ok(0),
    };
    let say = |e: qoltanba::Error| e.to_string();
    let network = match options.get("network").map(String::as_str).unwrap_or("test") {
        "main" => NetworkType::Main,
        "test" => NetworkType::Test,
        "regtest" => NetworkType::Regtest,
        other => return Err(format!("unknown network {other}: use main, test or regtest")),
    };
    if ["address", "index", "site"].iter().filter(|name| options.contains_key(**name)).count() > 1 {
        return Err("choose one of --address, --index and --site".into());
    }
    let wallet = |network| Wallet::from_phrase(&read(&need("phrase")?)?, network, number("account")?).map_err(say);
    let own_address = |wallet: &Wallet| -> Result<String, String> {
        let index = match options.get("site") {
            Some(host) => site::address_index(host),
            None => number("index")?,
        };
        Ok(wallet.address(network, index))
    };

    match command {
        "new" => {
            let phrase = bip0039::Mnemonic::<bip0039::English>::generate(bip0039::WordCount::Words24);
            write(options.get("out"), &format!("{}\n", phrase.phrase()))?;
            eprintln!("This is a test wallet. Anyone who sees the phrase can use it: do not send real money.");
        }
        "address" => println!("{}", own_address(&wallet(network)?)?),
        "sign" => {
            let message = match (options.get("message"), options.get("message-file")) {
                (Some(text), None) => text.clone(),
                (None, Some(path)) => read(path)?,
                _ => return Err("give the message with --message or --message-file".into()),
            };
            let message = SignedMessage::normalize(&message);
            SignedMessage::check(&message).map_err(|_| "the message contains a marker line".to_owned())?;
            match (site::sign_in_site(&message), options.get("site")) {
                (Some(asks), Some(host)) if !asks.eq_ignore_ascii_case(host) => {
                    return Err(format!("this text signs you in to {}, not to {host}", printable(asks)));
                }
                (Some(asks), _) => eprintln!("This text signs you in to {}.", printable(asks)),
                _ => {}
            }
            let (wallet, address) = match options.get("address") {
                Some(text) => {
                    let address = SignedAddress::parse(text).map_err(say)?;
                    if options.contains_key("network") && address.network != network {
                        return Err(format!("the address belongs to the network {}", address.network_name()));
                    }
                    (wallet(address.network)?, address)
                }
                None => {
                    let wallet = wallet(network)?;
                    let address = SignedAddress::parse(&own_address(&wallet)?).map_err(say)?;
                    (wallet, address)
                }
            };
            let signature = Prover::new().sign(&wallet, &address, message.as_bytes()).map_err(say)?;
            write(options.get("out"), &SignedMessage { address: address.text, message, signature }.encode())?;
        }
        "verify" => {
            let path = positional.first().ok_or("which file? example: qoltanba verify signed.txt")?;
            let invalid = |e: qoltanba::Error| format!("INVALID  {e}");
            let signed = SignedMessage::decode(&read(path)?).map_err(invalid)?;
            let address = SignedAddress::parse(&signed.address).map_err(invalid)?;
            Verifier::new().verify(&address, signed.message.as_bytes(), &signed.signature).map_err(invalid)?;
            println!("VALID  the owner of this address signed the message");
            println!("address: {} ({})", address.text, address.network_name());
            if !address.unproven.is_empty() {
                println!("note: the {} part of the address is not proven", address.unproven.join(" and "));
            }
            println!("message: {}", printable(&signed.message));
        }
        _ => unreachable!("listed in OPTIONS"),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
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
        assert_eq!(decode(text.as_bytes()).as_deref(), Some(text));
        assert_eq!(decode(&[&[0xef, 0xbb, 0xbf], text.as_bytes()].concat()).as_deref(), Some(text));
        assert_eq!(decode(&[&[0xff, 0xfe], &utf16[..]].concat()).as_deref(), Some(text));
        // cp1251, the old Russian encoding: refused instead of signing question marks.
        assert_eq!(decode(&[0xcf, 0xf0, 0xe8]), None);
    }

    #[test]
    fn a_message_cannot_repaint_the_terminal() {
        assert_eq!(printable("a\u{1b}[2Kb\r\nc"), "a\u{fffd}[2Kb\u{fffd}\nc");
    }
}
