//! vectors/vectors.json: signed texts that every implementation must accept or refuse in the same way.
//! Signatures are random, so the file is written once (WRITE_VECTORS=1) and only read after that.
use orchard::keys::{SpendAuthorizingKey, SpendingKey};
use orchard::primitives::redpallas::{SpendAuth, VerificationKey};
use qoltanba::{digest, text::SignedMessage, AddressSignature, Prover, SignedAddress, Verifier, Wallet};
use serde_json::{json, Value};
use zcash_address::{
    unified::{self, Container, Encoding, Receiver, Revision, Uitem},
    ConversionError, TryFromAddress, ZcashAddress,
};
use zcash_protocol::consensus::NetworkType::{self, Main, Test};

const PHRASE: &str = "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon \
                      abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art";
const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vectors/vectors.json");

/// A Sapling address from the examples of ZIP 321.
const ZIP321_ADDRESS: &str = "ztestsapling10yy2ex5dcqkclhc7z7yrnjq2z6feyjad56ptwlfgmy77dmaqqrl9gyhprdx59qgmsnyfska2kez";

struct SaplingBytes([u8; 43]);
impl TryFromAddress for SaplingBytes {
    type Error = ();
    fn try_from_sapling(_: NetworkType, data: [u8; 43]) -> Result<Self, ConversionError<()>> {
        Ok(Self(data))
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn check(verifier: &Verifier, text: &str) -> Result<(SignedAddress, SignedMessage), qoltanba::Error> {
    let signed = SignedMessage::decode(text)?;
    let address = SignedAddress::parse(&signed.address)?;
    verifier.verify(&address, signed.message.as_bytes(), &signed.signature)?;
    Ok((address, signed))
}

#[test]
fn every_vector_gives_the_expected_answer() {
    if std::env::var_os("WRITE_VECTORS").is_some() {
        std::fs::write(FILE, format!("{:#}\n", build())).unwrap();
    }
    let verifier = Verifier::new();
    let file: Value = serde_json::from_str(&std::fs::read_to_string(FILE).unwrap()).unwrap();
    assert_eq!(file["verifying_key"], verifier.fingerprint());
    let vectors = file["vectors"].as_array().unwrap();
    assert!(vectors.len() >= 15);
    for vector in vectors {
        let name = &vector["name"];
        match check(&verifier, vector["signed_text"].as_str().unwrap()) {
            Ok((address, signed)) => {
                let s = &signed.signature;
                assert_eq!(vector["valid"], true, "{name} was accepted");
                assert_eq!(vector["address"], address.text, "{name}");
                assert_eq!(vector["network"], address.network_name(), "{name}");
                assert_eq!(vector["message"], signed.message, "{name}");
                assert_eq!(vector["unproven"], json!(address.unproven), "{name}");
                assert_eq!(vector["rk"], hex(&s.rk), "{name}");
                let digest = digest(&address, &s.rk, &s.proof, signed.message.as_bytes());
                assert_eq!(vector["digest"], hex(&digest), "{name}");
            }
            Err(error) => {
                assert_eq!(vector["valid"], false, "{name} was refused: {error}");
                assert_eq!(vector["error"], error.to_string(), "{name}");
            }
        }
    }
}

fn build() -> Value {
    let prover = Prover::new();
    let verifier = Verifier::new();
    let mut vectors = Vec::new();
    let mut add = |name: &str, about: &str, text: String, expect_valid: bool| {
        let result = check(&verifier, &text);
        assert_eq!(result.is_ok(), expect_valid, "{name}");
        vectors.push(match result {
            Ok((address, signed)) => json!({
                "name": name, "about": about, "valid": true,
                "network": address.network_name(), "address": address.text, "message": signed.message,
                "unproven": address.unproven, "rk": hex(&signed.signature.rk),
                "digest": hex(&digest(&address, &signed.signature.rk, &signed.signature.proof, signed.message.as_bytes())),
                "signed_text": text,
            }),
            Err(error) => json!({
                "name": name, "about": about, "valid": false, "error": error.to_string(), "signed_text": text,
            }),
        });
    };
    let sign = |network: NetworkType, account: u32, address: Option<String>, index: u32, message: &str| {
        let wallet = Wallet::from_phrase(PHRASE, network, account).unwrap();
        let address = SignedAddress::parse(&address.unwrap_or_else(|| wallet.address(network, index))).unwrap();
        let signature = prover.sign(&wallet, &address, message.as_bytes()).unwrap();
        SignedMessage { address: address.text, message: message.to_owned(), signature }
    };

    let good = sign(Test, 0, None, 0, "I own this address.");
    add("testnet", "The first address of the test phrase.", good.encode(), true);
    add("mainnet", "Address number 7 on mainnet.", sign(Main, 0, None, 7, "I own this address.").encode(), true);
    add(
        "unicode",
        "Several lines and scripts.",
        sign(Test, 0, None, 0, "Бұл мекенжай менікі.\n\n这是我的地址 🙂").encode(),
        true,
    );
    add("empty", "An empty message.", sign(Test, 0, None, 0, "").encode(), true);
    add(
        "surrounded",
        "Text around the block is not a part of the message.",
        format!("Hi!\n{}Bye!\n", good.encode()),
        true,
    );
    add("windows", "The same text with Windows line ends.", good.encode().replace('\n', "\r\n"), true);

    // The same Orchard receiver next to a Sapling one, which the signature commits to but does not prove.
    let sapling = ZcashAddress::try_from_encoded(ZIP321_ADDRESS).unwrap().convert::<SaplingBytes>().unwrap().0;
    let orchard = {
        let (_, _, address) = unified::Address::decode(&good.address).unwrap();
        address.items().into_iter().next().unwrap()
    };
    let combined = unified::Address::try_from_items(
        Revision::R0,
        vec![Uitem::Data(orchard), Uitem::Data(Receiver::Sapling(sapling))],
    )
    .unwrap()
    .encode(&Test);
    let with_sapling = sign(Test, 0, Some(combined.clone()), 0, "I own this address.");
    add("two receivers", "The Sapling part is reported as not proven.", with_sapling.encode(), true);

    let mut bad = good.clone();
    bad.message = "I own this address!".into();
    add("changed message", "One character differs.", bad.encode(), false);
    let mut bad = good.clone();
    bad.address = sign(Test, 0, None, 1, "x").address;
    add("sibling address", "Another address of the same wallet.", bad.encode(), false);
    let mut bad = with_sapling;
    bad.address = good.address.clone();
    add("dropped receiver", "The Sapling receiver was cut out after signing.", bad.encode(), false);
    for (name, byte) in [("one-time key", 3), ("proof", 2000), ("signature", 32 + 4288 + 40)] {
        let mut bytes = good.signature.to_bytes();
        bytes[byte] ^= 1;
        let bad = SignedMessage { signature: AddressSignature::from_bytes(&bytes).unwrap(), ..good.clone() };
        add(&format!("flipped bit in the {name}"), &format!("Byte {byte}, lowest bit."), bad.encode(), false);
    }
    {
        // A thief takes the owner's proof and signs a new text with a key of their own. RedPallas is satisfied:
        // only the proof shows that this key has nothing to do with the address.
        let thief = SpendAuthorizingKey::from(&SpendingKey::from_bytes([7; 32]).unwrap());
        let key = thief.randomize(&<pasta_curves::pallas::Scalar as ff::Field>::ONE);
        let rk: [u8; 32] = (&VerificationKey::<SpendAuth>::from(&key)).into();
        let address = SignedAddress::parse(&good.address).unwrap();
        let message = "Send the prize to the thief.";
        let proof = good.signature.proof.clone();
        let sig = (&key.sign(rand::rng(), &digest(&address, &rk, &proof, message.as_bytes()))).into();
        let signature = AddressSignature { rk, proof, sig };
        let bad = SignedMessage { address: good.address.clone(), message: message.into(), signature };
        add(
            "stolen proof",
            "A valid RedPallas signature by a key that does not belong to the address.",
            bad.encode(),
            false,
        );
    }
    let text = good.encode();
    add(
        "cut short",
        "Four characters of the base64 are missing.",
        text.replacen("\n\n", "\n\nCUT", 1)
            .replacen("CUT", "", 1)
            .replace("==\n-----END", "\n-----END")
            .replace("=\n-----END", "\n-----END"),
        false,
    );
    add(
        "second address",
        "An additional Address header.",
        text.replace("\nVersion: 1\n", "\nVersion: 1\nAddress: u1other\n"),
        false,
    );
    add("version 2", "A version this library does not know.", text.replace("Version: 1", "Version: 2"), false);
    let no_orchard = unified::Address::try_from_items(Revision::R0, vec![Uitem::Data(Receiver::Sapling(sapling))])
        .unwrap()
        .encode(&Test);
    add(
        "no Orchard receiver",
        "There is nothing to prove for this address.",
        text.replace(&good.address, &no_orchard),
        false,
    );
    let last = if good.address.ends_with('q') { "p" } else { "q" };
    let damaged = format!("{}{last}", &good.address[..good.address.len() - 1]);
    add(
        "damaged address",
        "The last character is wrong, so the checksum of the address fails.",
        text.replace(&good.address, &damaged),
        false,
    );

    json!({
        "about": "Signed messages of Qoltanba version 1. An implementation must accept exactly the valid ones. See docs/spec.md.",
        "phrase": PHRASE,
        "warning": "The phrase is public. Never send money to these addresses.",
        "verifying_key": verifier.fingerprint(),
        "vectors": vectors,
    })
}
