//! The program as a user runs it: what it prints, what it refuses, and its exit codes.
//! Standard input is never a terminal here, so the program never waits for a typed phrase.
use serde_json::Value;
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const BIN: &str = env!("CARGO_BIN_EXE_qoltanba");
// Published BIP-39 conformance input, derived only during tests.
fn fixture() -> &'static str {
    static VALUE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        bip0039::Mnemonic::<bip0039::English>::from_entropy(&[0; 32]).unwrap().phrase().to_owned()
    });
    VALUE.as_str()
}
const ADDRESS: &str = "utest1sncndplmjvr6mfwtlevyugt95ywzr46f8yesvyvjgzyq5zj2nel3u8whfcuccz37wz4jjkn5pgszsn74fjc9s2gk\
                       rqfjw6l6hsh42cfg";

fn run(args: &[&str], input: Option<&[u8]>) -> Output {
    let mut child = Command::new(BIN)
        .args(args)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(input) = input {
        child.stdin.take().unwrap().write_all(input).unwrap();
    }
    child.wait_with_output().unwrap()
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap()
}
fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}
fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// An empty folder of its own for each test.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn phrase_file(folder: &Path) -> String {
    let path = folder.join("phrase.txt");
    std::fs::write(&path, format!("{}\n", fixture())).unwrap();
    path.to_str().unwrap().to_owned()
}

fn vectors(file: &str) -> Vec<Value> {
    let path = format!("{}/../../vectors/{file}", env!("CARGO_MANIFEST_DIR"));
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    file["vectors"].as_array().unwrap().clone()
}

#[test]
fn the_phrase_comes_from_a_file_in_any_windows_encoding_or_from_standard_input() {
    let folder = folder("sources");
    let utf8 = phrase_file(&folder);
    let utf16 = folder.join("phrase-utf16.txt");
    let bytes: Vec<u8> = [0xff, 0xfe].into_iter().chain(fixture().encode_utf16().flat_map(u16::to_le_bytes)).collect();
    std::fs::write(&utf16, bytes).unwrap();
    for output in [
        run(&["address", "--phrase", &utf8], None),
        run(&["address", "--phrase", utf16.to_str().unwrap()], None),
        run(&["address", "--phrase", "-"], Some(fixture().as_bytes())),
    ] {
        assert_eq!(code(&output), 0, "{}", stderr(&output));
        assert_eq!(stdout(&output), format!("{ADDRESS}\n"));
        assert!(!stderr(&output).contains("abandon"));
    }
}

#[test]
fn the_phrase_itself_is_refused_as_an_argument_and_never_repeated() {
    for value in [fixture(), "abandon art"] {
        let output = run(&["address", "--phrase", value], None);
        assert_eq!(code(&output), 2);
        assert!(stderr(&output).contains("not the phrase itself"), "{}", stderr(&output));
        assert!(!stderr(&output).contains("abandon") && stdout(&output).is_empty());
    }
}

#[test]
fn errors_about_the_phrase_file_do_not_repeat_its_name_or_content() {
    let folder = folder("phrase-errors");
    let missing = run(&["address", "--phrase", "secret-name-1234.txt"], None);
    assert_eq!(code(&missing), 1);
    assert!(stderr(&missing).contains("cannot read the phrase file"));
    assert!(!stderr(&missing).contains("secret-name-1234"));

    let large = folder.join("large.txt");
    std::fs::write(&large, format!("{}\n", fixture()).repeat(30)).unwrap();
    let output = run(&["address", "--phrase", large.to_str().unwrap()], None);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("larger than a recovery phrase"));

    let wrong = folder.join("wrong.txt");
    std::fs::write(&wrong, fixture().replace("art", "zcash")).unwrap();
    let output = run(&["address", "--phrase", wrong.to_str().unwrap()], None);
    assert_eq!(code(&output), 1);
    assert_eq!(stderr(&output).trim_end().lines().last(), Some("the recovery phrase is not valid"));
    assert!(!stderr(&output).contains("abandon"));

    let output = run(&["address", "--phrase", "-"], Some(format!("{}\n", fixture()).repeat(30).as_bytes()));
    assert_eq!(code(&output), 1);
    assert!(!stderr(&output).contains("abandon"));
}

#[test]
fn without_a_phrase_or_a_terminal_the_program_says_what_is_missing() {
    let output = run(&["address"], None);
    assert_eq!(code(&output), 2);
    assert!(stderr(&output).contains("--phrase is missing"));
}

#[test]
fn mistakes_in_the_command_line_exit_with_2() {
    let folder = folder("usage");
    let phrase = phrase_file(&folder);
    for args in [
        vec!["sing"],
        vec!["address", "--phrase", &phrase, "--netwrk", "main"],
        vec!["address", "--phrase"],
        vec!["address", "--phrase", &phrase, "--index", "1", "--index", "2"],
        vec!["address", "--phrase", &phrase, "--index", "1", "--site", "a.example"],
        vec!["address", "--phrase", &phrase, "--index", "-1"],
        vec!["address", "--phrase", &phrase, "--network", "moon"],
        vec!["address", "--phrase", &phrase, "--account", "2147483648"],
        vec!["address", "--phrase", &phrase, "extra"],
        vec!["sign", "--phrase", &phrase],
        vec!["sign", "--phrase", "-", "--message-file", "-"],
        vec!["verify"],
    ] {
        let output = run(&args, None);
        assert_eq!(code(&output), 2, "{args:?}: {}", stderr(&output));
        assert!(stdout(&output).is_empty(), "{args:?}");
    }
    let help = run(&["--help"], None);
    assert_eq!(code(&help), 0);
    assert!(stdout(&help).contains("Exit codes"));
}

#[test]
fn sign_then_verify_and_files_are_never_overwritten() {
    let folder = folder("sign");
    let phrase = phrase_file(&folder);
    let signed = folder.join("signed.txt");
    let signed = signed.to_str().unwrap();
    let output = run(&["sign", "--phrase", &phrase, "--message", "Сәлем, Алматы!", "--out", signed], None);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    let first = std::fs::read(signed).unwrap();

    let again = run(&["sign", "--phrase", &phrase, "--message", "other", "--out", signed], None);
    assert_eq!(code(&again), 1);
    assert_eq!(std::fs::read(signed).unwrap(), first, "an existing file was overwritten");

    let valid = run(&["verify", signed], None);
    assert_eq!(code(&valid), 0, "{}", stderr(&valid));
    assert!(stdout(&valid).starts_with("VALID"));
    assert!(stdout(&valid).contains(&format!("address: {ADDRESS} (test)")));
    assert!(stdout(&valid).contains("message: Сәлем, Алматы!"));
    assert!(!stdout(&valid).contains("warning"));

    let tampered = folder.join("tampered.txt");
    std::fs::write(&tampered, String::from_utf8(first).unwrap().replace("Алматы", "Астана")).unwrap();
    let invalid = run(&["verify", tampered.to_str().unwrap()], None);
    assert_eq!(code(&invalid), 1);
    assert!(stdout(&invalid).is_empty());
    assert!(stderr(&invalid).starts_with("INVALID"));
}

#[test]
fn a_recovery_phrase_is_never_signed() {
    let folder = folder("no-phrase-messages");
    let phrase = phrase_file(&folder);
    let output = run(&["sign", "--phrase", &phrase, "--message", fixture()], None);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("looks like a recovery phrase"));
    assert!(!stderr(&output).contains("abandon") && stdout(&output).is_empty());

    // The same through a file, and the phrase file itself as the message under another name.
    let copy = folder.join("notes.txt");
    std::fs::write(&copy, format!("my words:\n{}\n", fixture())).unwrap();
    let output = run(&["sign", "--phrase", &phrase, "--message-file", copy.to_str().unwrap()], None);
    assert_eq!(code(&output), 1);
    assert!(!stderr(&output).contains("abandon") && stdout(&output).is_empty());
    let same = folder.join(".").join("phrase.txt");
    let output = run(&["sign", "--phrase", &phrase, "--message-file", same.to_str().unwrap()], None);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("the message file is the phrase file"), "{}", stderr(&output));
}

#[test]
fn a_text_for_another_site_is_not_signed() {
    let folder = folder("site");
    let phrase = phrase_file(&folder);
    let text = "127.0.0.1:8790 wants you to sign in with your Zcash address.\n\nNonce: 1";
    let output = run(&["sign", "--phrase", &phrase, "--site", "evil.example", "--message", text], None);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("signs you in to 127.0.0.1:8790, not to evil.example"));
}

/// A sign-in text as the example server issues it.
fn login_text(first: &str, domain: &str, network: &str) -> String {
    format!(
        "{first} wants you to sign in with your Zcash address.\n\nSigning costs nothing and moves no money. Sign only \
         if you opened {first} yourself.\n\nDomain: {domain}\nNetwork: {network}\nNonce: q3ZxVb_1Lm2PdKsYtR9wAa\n\
         Issued At: 2026-12-19T10:00:00.000Z\nExpires At: 2026-12-19T10:05:00.000Z"
    )
}

#[test]
fn the_domain_and_network_lines_must_agree_with_the_site_and_the_network() {
    let folder = folder("login-lines");
    let phrase = phrase_file(&folder);
    let sign = |site: &str, message: &str, extra: &[&str]| {
        let args = [&["sign", "--phrase", &phrase, "--site", site, "--message", message][..], extra].concat();
        run(&args, None)
    };
    let refused = |output: Output, reason: &str| {
        assert_eq!(code(&output), 1, "{}", stderr(&output));
        assert!(stdout(&output).is_empty());
        assert!(stderr(&output).contains(reason), "{}", stderr(&output));
    };
    let site = "127.0.0.1:8787";
    refused(
        sign(site, &login_text(site, "other.example", "test"), &[]),
        "the Domain line of this text names other.example, not 127.0.0.1:8787",
    );
    refused(sign(site, &login_text(site, site, "test").replace("Domain: ", "Site: "), &[]), "no line \"Domain: HOST\"");
    let twice = login_text(site, site, "test").replace("Network: ", "Domain: other.example\nNetwork: ");
    refused(sign(site, &twice, &[]), "more than one Domain line");
    refused(
        sign(site, &login_text(site, site, "main"), &[]),
        "for the network main, but the signature would be for the network test",
    );
    refused(
        sign(site, &login_text(site, site, "test"), &["--network", "main"]),
        "for the network test, but the signature would be for the network main",
    );
    let twice = login_text(site, site, "test").replace("Nonce: ", "Network: main\nNonce: ");
    refused(sign(site, &twice, &[]), "more than one Network line");

    // The host is compared without regard to ASCII case, and a text without a Network line names no network.
    let signed = folder.join("signed.txt");
    let text = login_text("forum.example", "Forum.Example", "test");
    let output = sign("forum.example", &text, &["--out", signed.to_str().unwrap()]);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert!(stderr(&output).contains("This text signs you in to forum.example."));
    assert_eq!(code(&run(&["verify", signed.to_str().unwrap()], None)), 0);
    let text = login_text(site, site, "test").replace("Network: test\n", "");
    assert_eq!(code(&sign(site, &text, &[])), 0);
}

#[test]
fn new_wallets_are_written_once_and_kept_out_of_sight() {
    let folder = folder("new");
    let path = folder.join("phrase.txt");
    let path = path.to_str().unwrap();
    let output = run(&["new", "--out", path], None);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert!(stdout(&output).is_empty(), "the phrase was printed although it went to a file");
    let written = std::fs::read_to_string(path).unwrap();
    assert_eq!(written.split_whitespace().count(), 24);
    assert_eq!(code(&run(&["new", "--out", path], None)), 1);
    assert_eq!(std::fs::read_to_string(path).unwrap(), written);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // The new wallet works with the other commands.
    let output = run(&["address", "--phrase", path], None);
    assert_eq!(code(&output), 0, "{}", stderr(&output));
    assert!(stdout(&output).starts_with("utest1"));
    assert!(!stderr(&output).contains("other accounts"), "a file written by `new` can be read by others");
}

#[test]
fn verify_agrees_with_every_vector_and_reveals_hidden_characters() {
    let folder = folder("vectors");
    for (n, vector) in vectors("vectors.json").into_iter().chain(vectors("edge-cases.json")).enumerate() {
        let path = folder.join(format!("{n}.txt"));
        std::fs::write(&path, vector["signed_text"].as_str().unwrap()).unwrap();
        let output = run(&["verify", path.to_str().unwrap()], None);
        let name = &vector["name"];
        if vector["valid"] == true {
            assert_eq!(code(&output), 0, "{name}: {}", stderr(&output));
            let shown = stdout(&output);
            assert!(shown.contains(&format!("address: {} ", vector["address"].as_str().unwrap())), "{name}");
            assert!(shown.chars().all(|c| !c.is_control() || c == '\n'), "{name}: control characters printed");
            let hidden = vector.get("hidden").and_then(Value::as_array).cloned().unwrap_or_default();
            assert_eq!(shown.contains("warning:"), !hidden.is_empty(), "{name}");
            for code_point in hidden {
                assert!(shown.contains(&format!("<{}>", code_point.as_str().unwrap())), "{name}");
            }
        } else {
            assert_eq!(code(&output), 1, "{name}");
            assert_eq!(stderr(&output).trim_end(), format!("INVALID  {}", vector["error"].as_str().unwrap()), "{name}");
        }
    }
}

#[test]
fn site_versions_recover_old_accounts_and_login_requires_an_explicit_site() {
    let addr = |extra: &[&str]| {
        let result = run(&[&["address", "--phrase", "-"][..], extra].concat(), Some(fixture().as_bytes()));
        assert_eq!(code(&result), 0);
        stdout(&result)
    };
    let current = addr(&["--site", "forum.example"]);
    let old = addr(&["--site", "forum.example", "--site-version", "1"]);
    assert_ne!(current, old);
    assert_eq!(current, addr(&["--site", "Forum.Example", "--site-version", "2"]));
    assert_eq!(old, addr(&["--index", "2903597886"]));
    let text = "forum.example wants you to sign in with your Zcash address.\n\nNonce: 1";
    let result = run(&["sign", "--message", text], None);
    assert_eq!(code(&result), 2);
    assert!(stderr(&result).contains("requires --site"));
}
