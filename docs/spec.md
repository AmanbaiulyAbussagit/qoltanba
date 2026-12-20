# Signing messages with an Orchard receiver

| | |
|---|---|
| Status | Draft, experimental, not audited |
| Version | 1 |
| Reference implementation | `crates/core` in this repository |
| Test vectors | `vectors/vectors.json`, corner cases in `vectors/edge-cases.json` |

This document uses the notation of the [Zcash Protocol Specification](https://zips.z.cash/protocol/protocol.pdf). It is written in the style of a ZIP, but it is not one and nobody has assigned it a number.

## Motivation

The owner of a transparent address can sign a message. The draft [ZIP 304](https://zips.z.cash/zip-0304) proposes this for Sapling addresses. The Orchard receiver, which wallets use today and which Ironwood shares, has no such scheme.

A draft ZIP ([zcash/zips#1154](https://github.com/zcash/zips/pull/1154), December 2025 to January 2026) proposed to reuse the whole Orchard Action circuit for a "synthetic spend" with fixed inputs, about 5,120 bytes per signature. It was closed after a Zcash developer [explained](https://github.com/zcash/zips/pull/1154#issuecomment-3792902370) that the plan is a dedicated circuit made from the relevant part of the Orchard circuit.

This document describes an independent prototype of such a circuit. It is not the official scheme, and an official one may differ from it. The circuit has no note, nullifier, Merkle path or value, so a signature can never be mistaken for a part of a payment.

## What a signature means

A valid signature shows that its author

1. knew the spend validating key `ak`, the nullifier deriving key `nk` and the commitment randomness `rivk` behind the Orchard receiver of the address, and
2. could sign with the spend authorizing key `ask` that belongs to `ak`, and did so for exactly this message and this address.

It does not show

- who the author is, or that only one person has the key;
- that the address has received or holds money;
- when the message was signed. Put a date or a one-time code into the message if that matters;
- who owns the other receivers of the address. A verifier MUST report them as not proven.

A holder of the full viewing key alone cannot sign, because the last step needs `ask`.

## Inputs

- `address`: a unified address ([ZIP 316](https://zips.z.cash/zip-0316)) with an Orchard receiver `(d, pk_d)`. `address_text` is its canonical lowercase encoding. The prefix of the encoding names the network.
- `message`: a string of bytes.
- `g_d = DiversifyHash^Orchard(d)`.

## The statement

Public inputs, six elements of the Pallas base field in this order: the coordinates `x, y` of `rk`, of `g_d` and of `pk_d`. None of the points may be the identity.

The prover knows `ak`, `nk`, `rivk` and `α` such that

```
rk   = ak + [α] SpendAuthG
ivk  = Commit^ivk_rivk(Extract_P(ak), nk)
pk_d = [ivk] g_d
```

These are the "spend authority" and "diversified address integrity" conditions of the Orchard Action statement. The circuit uses the gadgets of the `orchard` and `halo2_gadgets` crates without changes, has 2^11 rows and is proven with Halo 2 over the Pasta curves. There is no trusted setup.

Implementations MUST use the corrected variable-base multiplication (`CircuitVersion::AnchoredBase`). The earlier version is unsound.

The verifying key is identified by the fingerprint, version 1:

```
S           = the Debug form of vk.pinned() in halo2_proofs 0.4.2, as UTF-8
fingerprint = BLAKE2b-128("QoltanbaVk_____1", S) = f035f91ad99a60dd060a0a8735ed7bf6
```

Prover and verifier must have the same one. `S` is not only a debugging output: `halo2_proofs` 0.4.2 hashes the same string into the transcript of every proof, as

```
transcript_repr = BLAKE2b-512("Halo2-Verify-Key", LE64(length(S)) || S), read as a little-endian
                  number and reduced modulo the order of the Vesta scalar field
                = 0x0cfa3e3aa833dc37357845b23b8deff18f86f00f97612af374b962e73084aca5
```

so a proof made under another `S` does not verify, and the fingerprint names exactly what proofs are bound to. The tests recompute both values from the key and check that the transcript starts with `transcript_repr` (`crates/core/tests/signature.rs`, `crates/core/tests/verifying-key-transcript.txt`). Another version of `halo2_proofs` may print `S` differently: then both values change, old signatures no longer verify, and the fingerprint gets a new version number. It is never redefined silently.

## Signing

1. Check that the wallet derives `(d, pk_d)`. Refuse otherwise.
2. Choose a fresh uniformly random `α`. Let `rsk = ask + α` and `rk = ak + [α] SpendAuthG`.
3. Create the proof `π` of the statement above. It has 4288 bytes.
4. Compute

```
proof_hash = BLAKE2b-256("QoltanbaProof__1", π)
digest     = BLAKE2b-256("QoltanbaMessage1",
                 LE64(length(address_text)) || address_text ||
                 rk || proof_hash ||
                 LE64(length(message)) || message)
```

5. Let `sig = RedPallas.Sign(rsk, digest)`, with the spend authorization parameters.
6. The signature is `rk || π || sig`: 32 + 4288 + 64 = 4384 bytes.

The quoted strings are the 16-byte personalization of BLAKE2b. `LE64` is a 64-bit little-endian number.

`α` MUST NOT be used twice. With a fresh one, two signatures of the same address share no key or proof.

## Verifying

1. Decode the address. Refuse if it has no Orchard receiver, if the `orchard` crate does not accept the receiver as an address, or if `pk_d` is not a valid point other than the identity. An address written in capitals (as in a QR code) is accepted; `address_text` in the digest is always the lowercase encoding.
2. Refuse unless the signature has exactly 4384 bytes and `rk` is a valid point.
3. Refuse unless `RedPallas.Verify(rk, digest, sig)` holds.
4. Refuse unless `π` verifies for the public inputs `(rk, g_d, pk_d)`.
5. Report the address, the network, the message and the receivers that are not proven.

Both steps 3 and 4 are necessary. Without the proof, anybody could sign with a key of their own (vector "stolen proof"). Without the signature, a proof could be reused for another message.

## Why the pieces are bound together

| Attack | What stops it | Vector |
|---|---|---|
| Change the message | `digest` covers it, with its length | changed message |
| Show the signature for another address of the same wallet | `digest` covers the address; the proof covers `g_d` and `pk_d` | sibling address |
| Cut a receiver out of the address, or add one | `digest` covers the whole encoding, not only the Orchard part | dropped receiver |
| Move the signature to another network | the encoding starts with the network's prefix | |
| Put the proof of one signature under another message | the proof is bound to `rk`, and only the owner can sign with `rk` | stolen proof |

## Text form

```
-----BEGIN ZCASH SIGNED MESSAGE-----
<message, UTF-8>
-----BEGIN ZCASH ADDRESS SIGNATURE-----
Version: 1
Address: <unified address>

<base64 of the signature, 64 characters per line>
-----END ZCASH ADDRESS SIGNATURE-----
```

- Before signing, the signer turns the line ends `\r\n` and `\r` into `\n` and removes line ends at the end of the message. It signs the result.
- The verifier turns `\r\n` into `\n` in the whole text and changes nothing else in the message.
- A signer MUST refuse a message with a line that starts with `-----BEGIN ZCASH` or `-----END ZCASH` once white space at both ends of the line is removed. A verifier MUST refuse such a text.
- Between the marker and the empty line there are exactly the two lines shown. A verifier MUST refuse anything else.
- The verifier ignores white space in the base64 text. It refuses other characters, missing padding and unused bits that are not zero.
- Text before the first marker and after the last one is not part of the message. A program that shows the result MUST show the message it verified, not the text it was given.
- A signer SHOULD refuse a message that looks like a recovery phrase: twelve or more words in a row from the BIP 39 English list, where numbers and punctuation between them do not count. The signed text is public. A verifier does not apply this rule. Test the signing policy with a throwaway fixture generated at runtime; do not publish recovery words.
- A program that shows a verified message SHOULD make visible the characters a reader does not see or that change the order of the text: control characters other than line feed and tab, bidirectional controls (U+202A–U+202E, U+2066–U+2069), zero width characters and the others listed in `text::is_hidden`. The signature covers them like any other character; a right-to-left override can make "pay 100" look like "pay 001" (vector "hidden characters").

## Signing in to a website

The server sends a text, the wallet signs it, the server checks it and uses the address as the account.

```
forum.example wants you to sign in with your Zcash address.

Signing costs nothing and moves no money. Sign only if you opened forum.example yourself.

Domain: forum.example
Network: test
Nonce: <128 random bits, base64url>
Issued At: 2026-12-19T10:00:00.000Z
Expires At: 2026-12-19T10:05:00.000Z
```

The server MUST

- keep every text it issued until it expires, and accept a signature only for exactly that text;
- accept each text once;
- refuse texts for another domain or an expired one, and addresses of another network;
- accept a text only from the client it was issued to, and verify the signature before it marks the text as used. A valid signature alone does not show who asked for the text: a stranger who sees a live text could sign it with an address of their own and use it up. Checking the signature first only stops invalid signatures from using it up.

The local example binds each text to the browser that requested it with a random 256-bit secret in an `HttpOnly; SameSite=Strict; Path=/api` cookie named `pending`, set with the text and cleared after a successful sign-in. A text sent with another secret, or with none, is refused as unknown before the proof check. A browser holds one such cookie, so a new text replaces its earlier one.

If an issued challenge is still live, capacity pressure MUST NOT revoke it. The local example refuses new challenges at capacity (HTTP 429), rechecks expiry after verification and uses a single synchronous verification path. Expiry is exclusive. A restart clears all state, including pending challenges. A distributed implementation needs atomic consumption in shared storage.

A client SHOULD compare the intended browser host with the host in the challenge. The demo worker checks the first line, `Domain` and `Network: test`. The CLI requires `--site HOST` for a recognized sign-in first line and compares that host case-insensitively with the first line and with exactly one `Domain` line. A `Network` line, if present (at most one), must name the network being signed for (`--network`, default `test`). Check the actual origin independently; a copied challenge does not authenticate the website. Do not treat a signature as proof of user presence or phishing resistance.

### Wallet policy: per-site addresses

The signature wire format remains version 1. The **wallet derivation** is separately versioned. For v2 (default), use the browser's ASCII `location.host`, including any non-default port. Supply IDNs as ASCII A-labels (`xn--…`), no scheme, path, query or credentials. The CLI expects this serialized value; it does not perform IDNA conversion. Trim surrounding whitespace and trailing periods from the complete input, then lowercase ASCII. Hash the resulting host without a terminating NUL:

| Wallet mode | BLAKE2b personalization (16 bytes) | Digest size | Interpretation |
|---|---|---:|---|
| v2 | `QoltanbaSite___2` | 11 bytes | Use all 11 bytes in order as the little-endian ZIP 32 diversifier index |
| legacy v1 | `QoltanbaSite___1` | 4 bytes | Little-endian u32, zero-extended to 11 bytes |

The digest size is a BLAKE2b parameter, **not** truncation of a longer digest. For `forum.example`, v2 index bytes are `22831e9e2866741aaadce6`; v1 is `2903597886` as a decimal integer.

**Migration:** the same test wallet and host produce different accounts between versions. Use `--site HOST --site-version 1` explicitly to reach an existing v1 address. Do not silently fall back or assume that changing versions transfers an account. The browser demo always uses a fresh wallet and v2.

This is a client convention. The verifier checks control of the supplied Orchard receiver and the signed text, not how a wallet chose the receiver. A different client can present a reused address. Collisions, IP addresses, timing, cookies, public messages and other identifiers can all connect accounts. See [the data flow and local server limits](privacy.md).

## Open questions

- The scheme and its implementation need a review by cryptographers.
- The fingerprint of the verifying key depends on how `halo2_proofs` prints the pinned key. Halo 2 itself binds proofs to that string, so this is pinned by tests, but a key encoding defined byte by byte would be easier for other implementations.
- A signature for all receivers of an address would need schemes for Sapling and transparent receivers next to this one.
