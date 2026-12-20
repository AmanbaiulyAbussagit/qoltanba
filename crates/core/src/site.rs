//! Signing in to websites: a separate address for every site, and reading which site a text signs in to.
use blake2b_simd::Params as Blake2b;

const SIGN_IN: &str = " wants you to sign in with your Zcash address.";

/// Legacy v1 index. Retained only for recovering existing site identities.
pub fn address_index(site: &str) -> u32 {
    let hash = Blake2b::new()
        .hash_length(4)
        .personal(b"QoltanbaSite___1")
        .hash(site.trim().trim_end_matches('.').to_ascii_lowercase().as_bytes());
    u32::from_le_bytes(hash.as_bytes().try_into().expect("4 bytes"))
}

/// v2 uses all 88 bits of a ZIP 32 diversifier index. Input is the browser's
/// ASCII host (including a non-default port), not a URL or display name.
/// This is a wallet policy, not a guarantee of anonymity or uniqueness.
pub fn site_index(site: &str) -> zip32::DiversifierIndex {
    let hash = Blake2b::new()
        .hash_length(11)
        .personal(b"QoltanbaSite___2")
        .hash(site.trim().trim_end_matches('.').to_ascii_lowercase().as_bytes());
    let bytes: [u8; 11] = hash.as_bytes().try_into().expect("11 bytes");
    bytes.into()
}

/// The site a message signs in to, or `None` for any other message.
pub fn sign_in_site(message: &str) -> Option<&str> {
    let site = message.lines().next()?.strip_suffix(SIGN_IN)?;
    (!site.is_empty() && !site.contains(char::is_whitespace)).then_some(site)
}

/// The values of every line `NAME: value` in a message, in order, such as the `Domain` of a sign-in text.
pub fn sign_in_field<'a>(message: &'a str, name: &str) -> Vec<&'a str> {
    message.lines().filter_map(|line| line.strip_prefix(name)?.strip_prefix(": ")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_index_stays_stable() {
        assert_eq!(address_index("Forum.Example"), address_index("forum.example."));
        assert_ne!(address_index("forum.example"), address_index("shop.example"));
        // Pinned: a change would give every user a new account on every site.
        assert_eq!(address_index("forum.example"), 2_903_597_886);
    }

    #[test]
    fn v2_site_index_is_stable_and_port_sensitive() {
        let index = site_index("forum.example");
        assert_eq!(index, site_index("Forum.Example."));
        assert_ne!(index, site_index("forum.example:8787"));
        assert_eq!(index.as_bytes(), &[34, 131, 30, 158, 40, 102, 116, 26, 170, 220, 230]);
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

    #[test]
    fn fields_are_whole_lines() {
        let text = format!("forum.example{SIGN_IN}\n\nDomain: forum.example\nNetwork: test\nMy Domain: x\nDomain:y");
        assert_eq!(sign_in_field(&text, "Domain"), ["forum.example"]);
        assert_eq!(sign_in_field(&text, "Network"), ["test"]);
        assert!(sign_in_field(&text, "Nonce").is_empty());
        assert_eq!(sign_in_field("Domain: a\nDomain: b", "Domain"), ["a", "b"]);
    }
}
