//! Randomized tests, with a fixed seed so that a failure can be repeated: changed signed texts never crash the
//! reader, and a change is either invisible to the verifier or makes the signature invalid.
use qoltanba::{text::SignedMessage, Error, SignedAddress, Verifier};
use rand::{rngs::StdRng, RngExt, SeedableRng};
use serde_json::Value;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/vectors.json");
const SEED: u64 = 0x5149_4c54_414e_4241; // "QOLTANBA"

/// The signed texts of the vector file that verify.
fn valid_texts() -> Vec<String> {
    let file: Value = serde_json::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
    file["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|vector| vector["valid"] == true)
        .map(|vector| vector["signed_text"].as_str().unwrap().to_owned())
        .collect()
}

/// Characters a mutation may put in: the ones of a signed text, line ends, and some that are not ASCII.
const ALPHABET: &[char] = &[
    'a', 'q', 'u', 'A', 'Z', '0', '9', '+', '/', '=', '-', ':', ' ', '\n', '\r', '\t', '\0', 'é', 'Қ', '\u{202E}',
    '\u{FEFF}', '😀',
];

fn mutate(rng: &mut StdRng, text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    for _ in 0..rng.random_range(1..=3) {
        let at = rng.random_range(0..=chars.len());
        match rng.random_range(0..5) {
            0 if at < chars.len() => chars[at] = ALPHABET[rng.random_range(0..ALPHABET.len())],
            1 if at < chars.len() => {
                chars.remove(at);
            }
            2 => chars.insert(at, ALPHABET[rng.random_range(0..ALPHABET.len())]),
            3 if at < chars.len() => {
                let end = (at + rng.random_range(1..80)).min(chars.len());
                chars.drain(at..end);
            }
            _ => {
                // A piece of the text again, somewhere else.
                let start = rng.random_range(0..chars.len());
                let end = (start + rng.random_range(1..80)).min(chars.len());
                let piece: Vec<char> = chars[start..end].to_vec();
                chars.splice(at..at, piece);
            }
        }
    }
    chars.into_iter().collect()
}

fn verify(verifier: &Verifier, text: &str) -> Result<SignedMessage, Error> {
    let signed = SignedMessage::decode(text)?;
    let address = SignedAddress::parse(&signed.address)?;
    verifier.verify(&address, signed.message.as_bytes(), &signed.signature)?;
    Ok(signed)
}

/// Thousands of changed texts are read without a panic; random strings too.
#[test]
fn reading_changed_texts_never_panics() {
    let mut rng = StdRng::seed_from_u64(SEED);
    let texts = valid_texts();
    let mut decoded = 0;
    for round in 0..20_000 {
        let text = mutate(&mut rng, &texts[round % texts.len()]);
        if let Ok(signed) = SignedMessage::decode(&text) {
            decoded += 1;
            let _ = SignedAddress::parse(&signed.address);
        }
        let noise: String =
            (0..rng.random_range(0..300)).map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())]).collect();
        assert!(SignedMessage::decode(&noise).is_err());
        assert!(SignedAddress::parse(&noise).is_err());
    }
    // Most changes land in the base64 or the address and are still read: the verifier is what refuses them.
    assert!(decoded > 1_000, "only {decoded} changed texts could be read");
}

/// A changed text verifies only if it reads back to exactly the same message, address and signature: changes
/// in the spaces of the base64 or around the two marker lines. Any other change makes it invalid.
#[test]
fn a_changed_text_verifies_only_if_it_says_the_same() {
    let mut rng = StdRng::seed_from_u64(SEED ^ 1);
    let verifier = Verifier::new();
    let texts = valid_texts();
    let originals: Vec<SignedMessage> = texts.iter().map(|text| verify(&verifier, text).unwrap()).collect();
    let (mut same, mut refused) = (0, 0);
    for round in 0..5_000 {
        let index = round % texts.len();
        let text = mutate(&mut rng, &texts[index]);
        let Ok(signed) = SignedMessage::decode(&text) else { continue };
        let original = &originals[index];
        // An address in capitals is the same address (ZIP 316); the signature binds its canonical form.
        let says_the_same = signed.message == original.message
            && signed.signature == original.signature
            && signed.address.to_lowercase() == original.address;
        match verify(&verifier, &text) {
            Ok(_) => {
                assert!(says_the_same, "a changed text verified:\n{text}");
                same += 1;
            }
            Err(_) => {
                assert!(!says_the_same || signed.address != original.address, "an unchanged text was refused:\n{text}");
                refused += 1;
            }
        }
    }
    assert!(same > 0 && refused > 100, "{same} unchanged, {refused} refused");
}

/// Encoding and reading back gives the same message, address and signature, whatever the message holds.
#[test]
fn encode_then_decode_is_the_identity() {
    let mut rng = StdRng::seed_from_u64(SEED ^ 2);
    let template = SignedMessage::decode(&valid_texts()[0]).unwrap();
    for _ in 0..2_000 {
        let message: String = (0..rng.random_range(0..200))
            .map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())])
            .filter(|&c| c != '\r')
            .collect();
        if SignedMessage::check(&message).is_err() {
            continue;
        }
        let signed = SignedMessage { message, ..template.clone() };
        assert_eq!(SignedMessage::decode(&signed.encode()).as_ref(), Ok(&signed), "{:?}", signed.message);
    }
}
