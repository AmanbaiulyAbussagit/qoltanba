//! The same library in the browser. Nothing leaves the page: there are no network calls here.
#![allow(clippy::new_without_default)] // the constructors are for JavaScript

use qoltanba::{
    text::{self, SignedMessage},
    Prover, SignedAddress, Verifier, Wallet,
};
use wasm_bindgen::prelude::*;
use zcash_protocol::consensus::NetworkType;

fn error(e: qoltanba::Error) -> JsError {
    JsError::new(&e.to_string())
}

/// What a valid signed message says.
#[wasm_bindgen(getter_with_clone)]
pub struct Checked {
    pub address: String,
    pub network: String,
    pub message: String,
    /// Receivers inside the address that the signature does not prove, separated by commas.
    pub unproven: String,
    /// Characters of the message that do not show or that reorder the text, as `U+202E`, separated by commas.
    /// A page that shows the message must reveal them.
    pub hidden: String,
}

#[wasm_bindgen]
pub struct Checker(Verifier);

#[wasm_bindgen]
impl Checker {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Checker {
        Checker(Verifier::new())
    }

    /// Throws with the reason if the signed text is not valid.
    pub fn check(&self, signed_text: &str) -> Result<Checked, JsError> {
        let signed = SignedMessage::decode(signed_text).map_err(error)?;
        let address = SignedAddress::parse(&signed.address).map_err(error)?;
        self.0.verify(&address, signed.message.as_bytes(), &signed.signature).map_err(error)?;
        let hidden: Vec<String> = text::hidden_characters(&signed.message).into_iter().map(text::code_point).collect();
        Ok(Checked {
            network: address.network_name().to_owned(),
            unproven: address.unproven.join(","),
            hidden: hidden.join(","),
            address: address.text,
            message: signed.message,
        })
    }

    pub fn fingerprint(&self) -> String {
        self.0.fingerprint()
    }
}

/// Signing in the page is for the demo wallet only: a real recovery phrase must never be typed into a website.
#[wasm_bindgen]
pub struct DemoSigner(Prover);

#[wasm_bindgen]
impl DemoSigner {
    #[wasm_bindgen(constructor)]
    pub fn new() -> DemoSigner {
        DemoSigner(Prover::new())
    }

    /// A checker that reuses this signer's key: no second wait of seconds.
    pub fn checker(&self) -> Checker {
        Checker(self.0.verifier())
    }

    pub fn sign(&self, phrase: &str, address: &str, message: &str) -> Result<String, JsError> {
        let address = SignedAddress::parse(address).map_err(error)?;
        let wallet = Wallet::from_phrase(phrase, address.network, 0).map_err(error)?;
        let message = SignedMessage::normalize(message);
        // Also refuses a message that looks like a recovery phrase: the signed text would publish it.
        SignedMessage::check_before_signing(&message).map_err(error)?;
        let signature = self.0.sign(&wallet, &address, message.as_bytes()).map_err(error)?;
        Ok(SignedMessage { address: address.text, message, signature }.encode())
    }
}

#[wasm_bindgen]
pub fn demo_phrase() -> String {
    bip0039::Mnemonic::<bip0039::English>::generate(bip0039::WordCount::Words24).phrase().to_owned()
}

#[wasm_bindgen]
pub fn demo_address(phrase: &str, index: u32) -> Result<String, JsError> {
    Ok(Wallet::from_phrase(phrase, NetworkType::Test, 0).map_err(error)?.address(NetworkType::Test, index))
}

/// Site-specific v2 address. Reuse and metadata can still link accounts.
#[wasm_bindgen]
pub fn demo_site_address(phrase: &str, site: &str) -> Result<String, JsError> {
    Ok(Wallet::from_phrase(phrase, NetworkType::Test, 0)
        .map_err(error)?
        .address_at(NetworkType::Test, qoltanba::site::site_index(site)))
}
