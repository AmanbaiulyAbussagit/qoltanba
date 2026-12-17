//! Signing in to websites: a separate address for every site, and reading which site a text signs in to.
use blake2b_simd::Params as Blake2b;

const SIGN_IN: &str = " wants you to sign in with your Zcash address.";

/// The index of the wallet address to use on `site` (its host, for example `forum.example`).
///
/// Addresses of one wallet cannot be linked without its viewing key, so sites that compare their user
/// lists do not find the same person. The wallet needs to remember nothing: the index follows from the name.
pub fn address_index(site: &str) -> u32 {
    let hash = Blake2b::new()
        .hash_length(4)
        .personal(b"QoltanbaSite___1")
        .hash(site.trim().trim_end_matches('.').to_ascii_lowercase().as_bytes());
    u32::from_le_bytes(hash.as_bytes().try_into().expect("4 bytes"))
}

/// The site a message signs in to, or `None` for any other message.
pub fn sign_in_site(message: &str) -> Option<&str> {
    let site = message.lines().next()?.strip_suffix(SIGN_IN)?;
    (!site.is_empty() && !site.contains(char::is_whitespace)).then_some(site)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_site_has_its_own_index() {
        assert_eq!(address_index("Forum.Example"), address_index("forum.example."));
        assert_ne!(address_index("forum.example"), address_index("shop.example"));
        // Pinned: a change would give every user a new account on every site.
        assert_eq!(address_index("forum.example"), 2_903_597_886);
    }

    #[test]
    fn only_a_sign_in_text_names_a_site() {
        let text = format!("forum.example{SIGN_IN}\n\nNonce: 1");
        assert_eq!(sign_in_site(&text), Some("forum.example"));
        assert_eq!(sign_in_site("I own this address"), None);
        assert_eq!(sign_in_site(&format!("a b{SIGN_IN}")), None);
        assert_eq!(sign_in_site(&format!("hello\nforum.example{SIGN_IN}")), None);
        assert_eq!(sign_in_site(""), None);
    }
}
