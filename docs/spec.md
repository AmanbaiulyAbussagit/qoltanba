# Signing messages with an Orchard receiver

| | |
|---|---|
| Status | Draft, experimental, not audited |
| Version | 1 |
| Reference implementation | `crates/core` in this repository |
| Test vectors | `vectors/vectors.json`, corner cases in `vectors/edge-cases.json` |

This document uses the notation of the [Zcash Protocol Specification](https://zips.z.cash/protocol/protocol.pdf). It is written in the style of a ZIP, but it is not one and nobody has assigned it a number.

## Motivation

The owner of a transparent address can sign a message. [ZIP 304](https://zips.z.cash/zip-0304) gives the same ability to Sapling addresses. The Orchard receiver, which wallets use today and which Ironwood shares, has no such scheme.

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
- A signer SHOULD refuse a message that looks like a recovery phrase: twelve or more words in a row from the BIP 39 English list, where numbers and punctuation between them do not count. The signed text is public. A verifier does not apply this rule (vector "recovery phrase as the message").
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
- verify the signature before it marks the text as used. Otherwise a stranger who sees the nonce could use it up.

The wallet SHOULD refuse when the first line names a site other than the one the user is on. This is what stops a fake site from passing on the text of a real one. `qoltanba sign --site HOST` does it.

### One address per site

A wallet has 2^88 addresses, and without its viewing key nobody can tell that two of them belong together. The wallet uses the address with the diversifier index

```
LE32(BLAKE2b-32("QoltanbaSite___1", host))
```

on each site. `host` is what the browser shows, in lowercase ASCII and without a dot at the end. International names are in their `xn--` form, and a port is included if it is not the usual one. It needs no storage, and two sites that compare their lists of users find no match. The IP address or anything the user types can still connect the accounts.

## Open questions

- The scheme and its implementation need a review by cryptographers.
- The fingerprint of the verifying key depends on how `halo2_proofs` prints the pinned key. Halo 2 itself binds proofs to that string, so this is pinned by tests, but a key encoding defined byte by byte would be easier for other implementations.
- A signature for all receivers of an address would need schemes for Sapling and transparent receivers next to this one.
