use qoltanba::{text::SignedMessage, Error, Prover, SignedAddress, Verifier, Wallet, SIGNATURE_BYTES};
use std::sync::OnceLock;
use zcash_protocol::consensus::NetworkType::{Main, Test};

// Published BIP-39 conformance input, derived only during tests.
fn fixture() -> &'static str {
    static VALUE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        bip0039::Mnemonic::<bip0039::English>::from_entropy(&[0; 32]).unwrap().phrase().to_owned()
    });
    VALUE.as_str()
}
const MESSAGE: &[u8] = "Бұл мекенжай менікі / I own this address".as_bytes();

fn prover() -> &'static Prover {
    static CELL: OnceLock<Prover> = OnceLock::new();
    CELL.get_or_init(Prover::new)
}
fn verifier() -> &'static Verifier {
    static CELL: OnceLock<Verifier> = OnceLock::new();
    CELL.get_or_init(Verifier::new)
}
fn wallet(account: u32) -> Wallet {
    Wallet::from_phrase(fixture(), Test, account).unwrap()
}

#[test]
fn honest_signature_verifies_and_every_change_is_rejected() {
    let wallet = wallet(0);
    let address = SignedAddress::parse(&wallet.address(Test, 0)).unwrap();
    let good = prover().sign(&wallet, &address, MESSAGE).unwrap();
    let check = |address: &SignedAddress, message: &[u8], signature: &_| verifier().verify(address, message, signature);
    assert_eq!(check(&address, MESSAGE, &good), Ok(()));
    assert_eq!(good.to_bytes().len(), SIGNATURE_BYTES);

    // Another message, another address of the same wallet, an address of another account.
    assert_eq!(check(&address, b"I own this address!", &good), Err(Error::Signature));
    let sibling = SignedAddress::parse(&wallet.address(Test, 1)).unwrap();
    assert_eq!(check(&sibling, MESSAGE, &good), Err(Error::Signature));

    // One flipped bit anywhere: the one-time key, the proof, the signature.
    for position in [0, 31, 32, 2000, 32 + 4287, 32 + 4288, SIGNATURE_BYTES - 1] {
        let mut bytes = good.to_bytes();
        bytes[position] ^= 1;
        let bad = qoltanba::AddressSignature::from_bytes(&bytes).unwrap();
        assert!(check(&address, MESSAGE, &bad).is_err(), "a change at byte {position} was accepted");
    }
}

#[test]
fn a_thief_cannot_reuse_a_proof_for_a_new_message() {
    // The thief has a valid signature of the owner and their own wallet.
    let owner = wallet(0);
    let thief = wallet(1);
    let address = SignedAddress::parse(&owner.address(Test, 0)).unwrap();
    let thief_address = SignedAddress::parse(&thief.address(Test, 0)).unwrap();
    let owners = prover().sign(&owner, &address, b"log in").unwrap();
    let thiefs = prover().sign(&thief, &thief_address, b"send me the prize").unwrap();

    assert_eq!(prover().sign(&thief, &address, b"send me the prize"), Err(Error::NotYourAddress));
    let mixes = [
        (owners.rk, owners.proof.clone(), thiefs.sig),
        (thiefs.rk, owners.proof.clone(), thiefs.sig),
        (thiefs.rk, thiefs.proof.clone(), thiefs.sig),
    ];
    for (rk, proof, sig) in mixes {
        let forged = qoltanba::AddressSignature { rk, proof, sig };
        assert!(verifier().verify(&address, b"send me the prize", &forged).is_err());
    }
}

#[test]
fn works_for_any_address_of_the_wallet_on_both_networks() {
    for (network, index) in [(Main, 0), (Main, 7), (Test, 123_456)] {
        let wallet = Wallet::from_phrase(fixture(), network, 0).unwrap();
        let address = SignedAddress::parse(&wallet.address(network, index)).unwrap();
        let signature = prover().sign(&wallet, &address, MESSAGE).unwrap();
        assert_eq!(verifier().verify(&address, MESSAGE, &signature), Ok(()));
    }
}

#[test]
fn two_signatures_share_no_key() {
    let wallet = wallet(0);
    let address = SignedAddress::parse(&wallet.address(Test, 0)).unwrap();
    let first = prover().sign(&wallet, &address, MESSAGE).unwrap();
    let second = prover().sign(&wallet, &address, MESSAGE).unwrap();
    assert_ne!(first.rk, second.rk);
    assert_ne!(first.proof, second.proof);
}

#[test]
fn text_form_survives_copying_through_windows() {
    let wallet = wallet(0);
    let address = SignedAddress::parse(&wallet.address(Test, 0)).unwrap();
    let message = SignedMessage::normalize("line one\r\nline two\r\n");
    let signature = prover().sign(&wallet, &address, message.as_bytes()).unwrap();
    let signed = SignedMessage { address: address.text.clone(), message, signature };
    let pasted = format!("look:\r\n{}\r\nthanks", signed.encode().replace('\n', "\r\n"));
    let read = SignedMessage::decode(&pasted).unwrap();
    assert_eq!(read, signed);
    let address = SignedAddress::parse(&read.address).unwrap();
    assert_eq!(verifier().verify(&address, read.message.as_bytes(), &read.signature), Ok(()));

    assert_eq!(SignedMessage::decode("hello"), Err(Error::Format));
    assert_eq!(SignedMessage::check("a\n-----BEGIN ZCASH ADDRESS SIGNATURE-----\nb"), Err(Error::Format));
}

#[test]
fn bad_addresses_are_refused() {
    assert!(matches!(SignedAddress::parse("not an address"), Err(Error::Address)));
    assert!(matches!(SignedAddress::parse("t1Hsc1LR8yKnbbe3twRp88p6vFfC5t7DLbs"), Err(Error::Address)));
    let mut text = wallet(0).address(Test, 0);
    text.pop();
    assert!(matches!(SignedAddress::parse(&text), Err(Error::Address)));
}

#[test]
fn the_parameter_file_is_what_anyone_can_compute() {
    use halo2_proofs::poly::commitment::Params;
    let mut fresh = Vec::new();
    Params::<pasta_curves::vesta::Affine>::new(qoltanba::circuit::K).write(&mut fresh).unwrap();
    if std::env::var_os("WRITE_PARAMS").is_some() {
        std::fs::write("src/params-k11.bin", &fresh).unwrap();
    }
    assert!(fresh == include_bytes!("../src/params-k11.bin"), "params-k11.bin is not the standard parameter set");
}

#[test]
fn the_verifying_key_is_pinned() {
    // If this changes, every old signature stops verifying: bump the version in text.rs and the docs.
    assert_eq!(verifier().fingerprint(), include_str!("verifying-key.txt").trim());
}

/// The fingerprint hashes a debug form of the verifying key. This test shows that it is the very string that
/// halo2 binds every proof to, so the fingerprint follows exactly what makes old proofs verify or not.
#[test]
fn the_fingerprint_covers_what_every_proof_is_bound_to() {
    use ff::FromUniformBytes;
    use halo2_proofs::transcript::{Blake2bWrite, Challenge255, Transcript};
    use pasta_curves::{vesta, Fp};

    let pinned = verifier().pinned();
    let fingerprint = blake2b_simd::Params::new().hash_length(16).personal(b"QoltanbaVk_____1").hash(pinned.as_bytes());
    assert_eq!(verifier().fingerprint(), fingerprint.to_hex().as_str());

    // halo2_proofs 0.4.2, VerifyingKey::from_parts: the representative of the key in transcripts.
    let hash = blake2b_simd::Params::new()
        .hash_length(64)
        .personal(b"Halo2-Verify-Key")
        .to_state()
        .update(&(pinned.len() as u64).to_le_bytes())
        .update(pinned.as_bytes())
        .finalize();
    let repr = Fp::from_uniform_bytes(hash.as_array());
    type Writer = Blake2bWrite<Vec<u8>, vesta::Affine, Challenge255<vesta::Affine>>;
    let challenge = |write: &dyn Fn(&mut Writer)| {
        let mut transcript = Writer::init(vec![]);
        write(&mut transcript);
        *transcript.squeeze_challenge_scalar::<()>()
    };
    let from_key = challenge(&|t| verifier().verifying_key().hash_into(t).unwrap());
    let from_string = challenge(&|t| t.common_scalar(repr).unwrap());
    assert_eq!(from_key, from_string, "halo2 binds proofs to another string than the one the fingerprint hashes");

    // Pinned as well, for implementations that compare transcripts rather than fingerprints.
    let repr_hex: String = ff::PrimeField::to_repr(&repr).iter().rev().map(|b| format!("{b:02x}")).collect();
    assert_eq!(repr_hex, include_str!("verifying-key-transcript.txt").trim());
}

/// The verifier a prover hands out is the same as a fresh one.
#[test]
fn the_verifier_of_a_prover_is_a_full_verifier() {
    let reused = prover().verifier();
    assert_eq!(reused.fingerprint(), verifier().fingerprint());
    let wallet = wallet(0);
    let address = SignedAddress::parse(&wallet.address(Test, 0)).unwrap();
    let signature = prover().sign(&wallet, &address, MESSAGE).unwrap();
    assert_eq!(reused.verify(&address, MESSAGE, &signature), Ok(()));
    assert_eq!(reused.verify(&address, b"other", &signature), Err(Error::Signature));
}

/// Account numbers above the ZIP 32 limit are refused with their own error, not as a bad phrase.
#[test]
fn a_large_account_number_is_named_as_such() {
    assert!(matches!(Wallet::from_phrase(fixture(), Test, 0x8000_0000), Err(Error::Account)));
    assert!(Wallet::from_phrase(fixture(), Test, 0x7fff_ffff).is_ok());
    assert!(matches!(Wallet::from_phrase("invalid test input", Test, 0), Err(Error::Phrase)));
}
