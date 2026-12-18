//! Reading a unified address: which receiver the signature proves, and which ones it does not.
use group::{Group, GroupEncoding};
use pasta_curves::{arithmetic::CurveExt, pallas};
use zcash_address::unified::{self, Container, Encoding, Receiver};
use zcash_protocol::consensus::NetworkType;

use crate::Error;

/// A unified address with an Orchard receiver (Ironwood uses the same receiver).
#[derive(Clone, Debug)]
pub struct SignedAddress {
    /// The whole address in its canonical (lowercase) form.
    pub text: String,
    pub network: NetworkType,
    /// The other receivers inside the address. The signature commits to them but does not prove who owns them.
    pub unproven: Vec<&'static str>,
    pub(crate) orchard: [u8; 43],
    pub(crate) g_d: pallas::Point,
    pub(crate) pk_d: pallas::Point,
}

impl SignedAddress {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let text = text.trim();
        let (network, _revision, address) = unified::Address::decode(text).map_err(|_| Error::Address)?;
        let mut orchard = None;
        let mut unproven = Vec::new();
        for item in address.items() {
            match item {
                Receiver::Orchard(raw) => orchard = Some(raw),
                Receiver::Sapling(_) => unproven.push("Sapling"),
                Receiver::P2pkh(_) | Receiver::P2sh(_) | Receiver::PqP2sh(_) => unproven.push("transparent"),
                _ => unproven.push("unknown"),
            }
        }
        let orchard = orchard.ok_or(Error::NoOrchardReceiver)?;
        // Accept exactly the receivers that the `orchard` crate accepts, so that a wallet and this library never
        // disagree about which addresses exist.
        if bool::from(orchard::Address::from_raw_address_bytes(&orchard).is_none()) {
            return Err(Error::Address);
        }
        let pk_d: [u8; 32] = orchard[11..].try_into().expect("43 - 11 = 32");
        let pk_d = Option::<pallas::Point>::from(pallas::Point::from_bytes(&pk_d)).ok_or(Error::Address)?;
        if bool::from(pk_d.is_identity()) {
            return Err(Error::Address);
        }
        // QR codes may hold the address in capitals: the signature always covers the lowercase form.
        let text = address.encode(&network);
        Ok(Self { text, network, unproven, g_d: diversify_hash(&orchard[..11]), orchard, pk_d })
    }

    pub fn network_name(&self) -> &'static str {
        network_name(self.network)
    }
}

pub fn network_name(network: NetworkType) -> &'static str {
    match network {
        NetworkType::Main => "main",
        NetworkType::Test => "test",
        NetworkType::Regtest => "regtest",
    }
}

/// DiversifyHash^Orchard (protocol specification, section 5.4.1.6).
fn diversify_hash(d: &[u8]) -> pallas::Point {
    let hash = pallas::Point::hash_to_curve("z.cash:Orchard-gd");
    let g_d = hash(d);
    if bool::from(g_d.is_identity()) {
        hash(&[])
    } else {
        g_d
    }
}
