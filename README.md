# Қолтаңба (Qoltanba): sign with a shielded Zcash address

Zcash Build Weekend Kazakhstan, December 2026. Category: **Identity, Access & Communication**. "Қолтаңба" is Kazakh for "signature".

Prove that a shielded address is yours, or sign in to a website with it. You make no payment and reveal no key, balance or history. Anyone can check the signature in a second.

<img src="docs/page.png" width="520" alt="The page has checked a signed text: valid, with the message and the address">

## 1. Team

- Name: _to be filled in before submission_
- Role: _to be filled in before submission_

## 2. Project Description

**The problem.** With a transparent Zcash address you can sign a message and show that the address is yours. With a modern shielded address (Orchard, Ironwood) you cannot: the standard, [ZIP 304](https://zips.z.cash/zip-0304), covers only the older Sapling addresses. People who need to prove an address today have to send a payment, use a transparent address, or hand over a viewing key and with it their history.

**Who it is for.**

- Someone who has to show a counterparty or an exchange that a withdrawal address is theirs.
- Websites that want accounts without passwords, email addresses or phone numbers.
- Wallet developers: the core is a library, with a specification and test vectors.

**How it works.** The signer creates a zero-knowledge proof of one sentence: "I know the keys behind this address, and this one-time key comes from them." Then the one-time key signs the message together with the whole address. The checker learns the address and the message, and nothing else.

In this repository:

| Folder | What |
|---|---|
| `crates/core` | the library: circuit, signing, checking, text format |
| `crates/cli` | the `qoltanba` program |
| `crates/wasm`, `web/` | the same library in a browser, and a page in English, Kazakh and Russian |
| `examples/login` | "Sign in with Zcash": a small server without dependencies |
| `docs/spec.md` | the protocol, written so that others can implement it |
| `vectors/vectors.json` | 19 signed texts, valid and corrupted, to compare implementations |

## 3. Zcash Integration

**What it adds to Zcash:** message signatures for the Orchard receiver of unified addresses. A draft standard for this ([zcash/zips#1154](https://github.com/zcash/zips/pull/1154)) was closed in January 2026, because the plan is a dedicated circuit made from the relevant part of the Orchard circuit. This project is an independent prototype of exactly that, working from end to end. It is not the official scheme.

**What it uses:** the official `orchard` 0.16.0, `halo2_proofs` and `halo2_gadgets` crates, RedPallas signatures, ZIP 32 key derivation and ZIP 316 unified addresses. Every gadget of the circuit comes unchanged from these crates.

| Information | Who can see it |
|---|---|
| Recovery phrase, spending and viewing keys | Nobody. They stay in the program |
| Balance and payment history | Nobody. They are not part of a signature |
| The address and the message | Everyone who is shown the signature |
| That two signatures come from the same wallet | Nobody, if the addresses are different |

**One address per site.** The sign-in derives a separate address of your wallet for every website. Two sites that compare their user lists cannot find the same person that way.

## 4. Installation

**Prerequisites:** [Git](https://git-scm.com) and [Node.js 22](https://nodejs.org) or later for the page and the sign-in example. For the command-line program also [Rust](https://rustup.rs) 1.100, the version we used. On Windows Rust needs the Visual Studio Build Tools, or the `x86_64-pc-windows-gnu` toolchain with `dlltool` and `as` in the PATH.

**Dependencies:** none for the page and the sign-in example, the WebAssembly file is in the repository. Cargo downloads those of the program.

**Installation steps:**

```
git clone REPOSITORY_URL qoltanba
cd qoltanba
```

Only for the command-line program:

```
cargo build --release --locked
```

The program is then `target/release/qoltanba`. It is one file and can be copied anywhere.

To build the WebAssembly file yourself as well, with [`wasm-bindgen`](https://github.com/wasm-bindgen/wasm-bindgen/releases/tag/0.2.130) 0.2.130:

```
rustup target add wasm32-unknown-unknown
cargo build --release --locked --target wasm32-unknown-unknown -p qoltanba-wasm
wasm-bindgen --target web --out-dir web/pkg target/wasm32-unknown-unknown/release/qoltanba_wasm.wasm
```

## 5. Running the Project

**Configuration:** none. No internet connection and no coins are needed.

### The page and the sign-in

```
node examples/login/server.mjs
```

- http://127.0.0.1:8787/ : press **Insert an example**, then **Change one letter**. Below, create a test wallet and sign your own message.
- http://127.0.0.1:8787/login/ : press **Sign with the test wallet**, then **Sign in**. Then try **Send the same signature again**: the server refuses.

Signing in the browser takes about 7 seconds on our desktop PC, checking 0.3 seconds. Set the variable `PORT` if 8787 is taken.

### The command line

Run these in the main folder, in PowerShell or in a Linux or macOS terminal:

```
target/release/qoltanba new --out phrase.txt
target/release/qoltanba address --phrase phrase.txt
target/release/qoltanba sign --phrase phrase.txt --index 0 --message "This address is mine" --out signed.txt
target/release/qoltanba verify signed.txt
```

Signing takes 0.6 seconds. `target/release/qoltanba help` lists everything else. The program never overwrites a file: delete `signed.txt` before you sign again.

To sign in with the command line, open the sign-in page and press **Save the text to a file**. Move `login.txt` from your downloads to the main folder and run this within five minutes:

```
target/release/qoltanba sign --phrase phrase.txt --site 127.0.0.1:8787 --message-file login.txt --out signed-login.txt
```

Paste the contents of `signed-login.txt` into the page and press **Sign in**. Now do it again with `--site evil.example`: the program refuses, because the text signs in to another site. That is how it protects you from a fake page that passes on the text of a real one.

**Real wallets.** The program also accepts the phrase of an existing wallet and `--address` with one of its addresses, and `--network main`. The code has had no audit, so we advise against using a wallet with money in it.

## 6. Testing

| Command | Expected result |
|---|---|
| `cargo test --release --locked` | 41 tests pass: circuit, signatures, forgeries, vectors, file formats, the recovery phrase prompt and files, thousands of randomly changed texts |
| `node --test` | 19 tests pass in about 85 seconds: all vectors in WebAssembly, the sign-in rules, the server, and a WebAssembly signature checked by the program that `cargo test` built. One more, the comparison of addresses with Zingo PC, runs only when `ZINGO_NATIVE` names its `native.node`, and is skipped otherwise |

We ran both on Windows 11, and checked that the code compiles for Linux and macOS. `.github/workflows/test.yml` runs the tests on all three after every push.

By hand:

1. Sign a message and verify it: `VALID`.
2. Change one letter in `signed.txt` and verify again: `INVALID  the message or the address was changed after signing`.
3. Restore `phrase.txt` in a wallet, on testnet. It shows the same address. We did this with the engine of Zingo PC 3.1.1: the first address was identical, and signatures for four of the wallet's addresses were valid, two of them with a Sapling part.

The sign-in server is tested to refuse a text of another site, an expired one, one that was used already, one it never issued, a changed one, and an address of another network.

## 7. Project Limitations

**Incomplete**

- No wallet supports this yet. For your own address you need the command-line program.
- The sign-in example keeps its accounts in memory, and they are gone after a restart. A site on the internet also needs HTTPS.

**Known issues**

- **The cryptography has not been audited.** Do not guard money or anything important with it.
- Only the Orchard part of an address is proven. If the address has other parts, the program and the page say so.
- A signature shows the address to everyone who sees it. It proves neither who the person is nor that the address holds money.
- A website must never ask for a recovery phrase. Our page has no field for one and signs only with a throwaway test wallet that it makes itself.

**What is whose.** The `orchard` and `halo2` crates are by the Zcash developers, MIT or Apache-2.0. The parameter file `params-k11.bin` is the standard one, anyone can recompute it, and a test does. Our code is also MIT or Apache-2.0, at your choice.

**When it was made.** The circuit, the library, a first version of the program and its tests were made on 17 December 2026, before the hackathon began. The page, the sign-in, the test vectors, the specification and the Windows fixes followed on the night of 17 to 18 December.

**AI.** Claude Code, an AI assistant, wrote most of the code, the tests and the documentation to our instructions.

## 8. Demo

- Video: VIDEO_URL
- Application: APPLICATION_URL

## Licence

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
