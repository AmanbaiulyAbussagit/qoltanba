//! Qoltanba: sign a message with a shielded Zcash address.
//!
//! A signature shows that its author holds the spending key behind the Orchard receiver of a unified
//! address, and that they approved one exact message. It reveals no key, no balance and no history, and
//! needs no transaction.
//!
//! EXPERIMENTAL: the circuit has not been audited. Do not use it to guard money.
pub mod address;
pub mod circuit;
pub mod site;
pub mod text;

use blake2b_simd::Params as Blake2b;
use ff::Field;
use group::{Curve, GroupEncoding};
use halo2_proofs::{
    circuit::Value,
    plonk::{self, ProvingKey, SingleVerifier, VerifyingKey},
    poly::commitment::Params,
    transcript::{Blake2bRead, Blake2bWrite},
};
use orchard::{
    keys::{FullViewingKey, Scope, SpendAuthorizingKey, SpendingKey},
    primitives::redpallas::{Signature, SpendAuth, VerificationKey},
};
use pasta_curves::{pallas, vesta};
use zcash_protocol::consensus::NetworkType;

pub use address::SignedAddress;
use circuit::{public_inputs, AddressCircuit};

/// Size of the zero-knowledge proof in bytes.
pub const PROOF_BYTES: usize = 4288;
/// Size of the whole signature: `rk`, the proof, then the RedPallas signature.
pub const SIGNATURE_BYTES: usize = 32 + PROOF_BYTES + 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not a valid unified address.
    Address,
    /// The address has no Orchard receiver, so there is nothing this scheme can prove.
    NoOrchardReceiver,
    /// The wallet does not own this address.
    NotYourAddress,
    /// The recovery phrase is not valid.
    Phrase,
    /// The signature text is damaged or has the wrong length.
    Format,
    /// The proof does not show that the signer owns this address.
    Proof,
    /// The message, the address or the proof is not the one that was signed.
    Signature,
    /// The prover failed.
    Prover,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Error::Address => "this is not a valid unified address",
            Error::NoOrchardReceiver => "the address has no Orchard receiver",
            Error::NotYourAddress => "this wallet does not own the address",
            Error::Phrase => "the recovery phrase is not valid",
            Error::Format => "the signature text is damaged",
            Error::Proof => "the proof does not match the address",
            Error::Signature => "the message or the address was changed after signing",
            Error::Prover => "could not create the proof",
        })
    }
}
impl std::error::Error for Error {}

/// The spending key of one account.
#[derive(Clone)]
pub struct Wallet {
    sk: SpendingKey,
    fvk: FullViewingKey,
}

impl Wallet {
    /// ZIP 32 derivation, the same one wallets use: m/32'/coin'/account'.
    pub fn from_seed(seed: &[u8], network: NetworkType, account: u32) -> Result<Self, Error> {
        let coin = if network == NetworkType::Main { 133 } else { 1 };
        let account = zip32::AccountId::try_from(account).map_err(|_| Error::Phrase)?;
        let sk = SpendingKey::from_zip32_seed(seed, coin, account).map_err(|_| Error::Phrase)?;
        Ok(Self { fvk: FullViewingKey::from(&sk), sk })
    }

    pub fn from_phrase(phrase: &str, network: NetworkType, account: u32) -> Result<Self, Error> {
        let words = phrase.split_whitespace().collect::<Vec<_>>().join(" ");
        let mnemonic = bip0039::Mnemonic::<bip0039::English>::from_phrase(&words).map_err(|_| Error::Phrase)?;
        Self::from_seed(&mnemonic.to_seed(""), network, account)
    }

    /// An address with only an Orchard receiver. Real wallets may add other receivers.
    pub fn address(&self, network: NetworkType, index: u32) -> String {
        use zcash_address::unified::{self, Encoding, Receiver, Revision, Uitem};
        let raw = self.fvk.address_at(index, Scope::External).to_raw_address_bytes();
        unified::Address::try_from_items(Revision::R0, vec![Uitem::Data(Receiver::Orchard(raw))])
            .expect("one receiver")
            .encode(&network)
    }

    fn scope_of(&self, address: &SignedAddress) -> Option<Scope> {
        let raw = Option::from(orchard::Address::from_raw_address_bytes(&address.orchard))?;
        self.fvk.scope_for_address(&raw)
    }

    pub fn owns(&self, address: &SignedAddress) -> bool {
        self.scope_of(address).is_some()
    }
}

/// A signature by a shielded address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressSignature {
    pub rk: [u8; 32],
    pub proof: Vec<u8>,
    pub sig: [u8; 64],
}

impl AddressSignature {
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.rk[..], &self.proof, &self.sig].concat()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() != SIGNATURE_BYTES {
            return Err(Error::Format);
        }
        Ok(Self {
            rk: bytes[..32].try_into().expect("checked length"),
            proof: bytes[32..32 + PROOF_BYTES].to_vec(),
            sig: bytes[32 + PROOF_BYTES..].try_into().expect("checked length"),
        })
    }
}

/// What RedPallas signs: the whole address text, the one-time key, the proof and the message.
/// Public so that another implementation can compare this value with its own.
pub fn digest(address: &SignedAddress, rk: &[u8; 32], proof: &[u8], message: &[u8]) -> [u8; 32] {
    let proof_hash = Blake2b::new().hash_length(32).personal(b"QoltanbaProof__1").hash(proof);
    let hash = Blake2b::new()
        .hash_length(32)
        .personal(b"QoltanbaMessage1")
        .to_state()
        .update(&(address.text.len() as u64).to_le_bytes())
        .update(address.text.as_bytes())
        .update(rk)
        .update(proof_hash.as_bytes())
        .update(&(message.len() as u64).to_le_bytes())
        .update(message)
        .finalize();
    hash.as_bytes().try_into().expect("32 bytes")
}

/// Checks signatures. Building it takes up to a second, so keep one and reuse it.
pub struct Verifier {
    params: Params<vesta::Affine>,
    vk: VerifyingKey<vesta::Affine>,
}

impl Default for Verifier {
    fn default() -> Self {
        Self::new()
    }
}

/// The public parameters of the proof system for `K`. They hold no secret and need no ceremony: anyone can
/// recompute them with `Params::new(K)`, and a test checks that this file is exactly that. Reading them is
/// several times faster than computing them, which matters in a browser.
const PARAMS: &[u8] = include_bytes!("params-k11.bin");

fn params() -> Params<vesta::Affine> {
    Params::read(&mut &PARAMS[..]).expect("the file is checked by a test")
}

impl Verifier {
    pub fn new() -> Self {
        let params = params();
        let vk = plonk::keygen_vk(&params, &AddressCircuit::default()).expect("the circuit is fixed");
        Self { params, vk }
    }

    /// Fingerprint of the verifying key. Signer and verifier must agree on it.
    pub fn fingerprint(&self) -> String {
        let hash = Blake2b::new()
            .hash_length(16)
            .personal(b"QoltanbaVk_____1")
            .hash(format!("{:?}", self.vk.pinned()).as_bytes());
        hash.to_hex().to_string()
    }

    pub fn verify(&self, address: &SignedAddress, message: &[u8], signature: &AddressSignature) -> Result<(), Error> {
        let rk = VerificationKey::<SpendAuth>::try_from(signature.rk).map_err(|_| Error::Signature)?;
        let rk_point =
            Option::<pallas::Point>::from(pallas::Point::from_bytes(&signature.rk)).ok_or(Error::Signature)?;
        rk.verify(
            &digest(address, &signature.rk, &signature.proof, message),
            &Signature::<SpendAuth>::from(signature.sig),
        )
        .map_err(|_| Error::Signature)?;

        let inputs = public_inputs(&rk_point, &address.g_d, &address.pk_d).ok_or(Error::Proof)?;
        let mut transcript = Blake2bRead::<_, vesta::Affine, _>::init(&signature.proof[..]);
        let strategy = SingleVerifier::new(&self.params);
        plonk::verify_proof(&self.params, &self.vk, strategy, &[&[&inputs[..]]], &mut transcript)
            .map_err(|_| Error::Proof)
    }
}

/// Creates signatures. Building it takes up to a second, so keep one and reuse it.
pub struct Prover {
    params: Params<vesta::Affine>,
    pk: ProvingKey<vesta::Affine>,
}

impl Default for Prover {
    fn default() -> Self {
        Self::new()
    }
}

impl Prover {
    pub fn new() -> Self {
        let Verifier { params, vk } = Verifier::new();
        let pk = plonk::keygen_pk(&params, vk, &AddressCircuit::default()).expect("the circuit is fixed");
        Self { params, pk }
    }

    pub fn sign(&self, wallet: &Wallet, address: &SignedAddress, message: &[u8]) -> Result<AddressSignature, Error> {
        let scope = wallet.scope_of(address).ok_or(Error::NotYourAddress)?;
        let mut rng = rand::rng();
        // A fresh alpha for every signature: rk never repeats, so signatures cannot be linked by key.
        let alpha = pallas::Scalar::random(&mut rng);
        let rsk = SpendAuthorizingKey::from(&wallet.sk).randomize(&alpha);
        let rk: [u8; 32] = (&VerificationKey::<SpendAuth>::from(&rsk)).into();
        let rk_point = Option::<pallas::Point>::from(pallas::Point::from_bytes(&rk)).ok_or(Error::Prover)?;

        let ak: [u8; 32] = wallet.fvk.to_bytes()[..32].try_into().expect("ak is the first field");
        let ak = Option::<pallas::Point>::from(pallas::Point::from_bytes(&ak)).ok_or(Error::Prover)?;
        let circuit = AddressCircuit {
            ak: Value::known(ak.to_affine()),
            nk: Value::known(wallet.fvk.nk().inner()),
            rivk: Value::known(wallet.fvk.rivk(scope).inner()),
            alpha: Value::known(alpha),
            g_d: Value::known(address.g_d.to_affine()),
        };
        let inputs = public_inputs(&rk_point, &address.g_d, &address.pk_d).ok_or(Error::Prover)?;
        let mut transcript = Blake2bWrite::<_, vesta::Affine, _>::init(vec![]);
        plonk::create_proof(&self.params, &self.pk, &[circuit], &[&[&inputs[..]]], &mut rng, &mut transcript)
            .map_err(|_| Error::Prover)?;
        let proof = transcript.finalize();
        if proof.len() != PROOF_BYTES {
            return Err(Error::Prover);
        }
        let sig: [u8; 64] = (&rsk.sign(&mut rng, &digest(address, &rk, &proof, message))).into();
        Ok(AddressSignature { rk, proof, sig })
    }
}
