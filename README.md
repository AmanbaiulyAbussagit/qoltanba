# Қолтаңба · Qoltanba

**Prove control of an Orchard receiver without sending ZEC or sharing a viewing key.** Sign a message, verify it offline, or use a one-time challenge to sign in to a local website.

Zcash Build Weekend Kazakhstan 2026 · **VI — Developer Tools & Infrastructure (SDKs/libraries; privacy, security and protocol development)** · English / Қазақша / Русский

A Rust library, CLI, specification and test vectors that let wallet developers add Orchard address signatures; includes a local sign-in example.

[Demo](#8-demo) · [Browser walkthrough](#browser-walkthrough) · [Specification](docs/spec.md) · [Privacy and trust boundaries](docs/privacy.md)

> **Experimental, not audited.** Use disposable test wallets only. Never type a recovery phrase into a website. The signature exposes the address and message. It does not prove a person's identity, balance or control of other receivers.

```sh
git clone https://github.com/AmanbaiulyAbussagit/qoltanba.git
cd qoltanba
node examples/login/server.mjs
```

Open **[the signature page](http://127.0.0.1:8787/)** or **[the sign-in demo](http://127.0.0.1:8787/login/)**. Node.js 22+ is sufficient; no `npm install`, blockchain node, API credentials or coins required. The browser uses the included WebAssembly build. The server listens only on the loopback interface.

<img src="docs/page.png" width="520" alt="A newly signed Zcash Build Weekend message verified in the local browser demo">

## 1. Team

**Qoltanba** (“signature” in Kazakh)

| Member | Role |
|---|---|
| Amanbaiuly Abussagit | Development lead, AI-assisted implementation and review |
| Bissen Abilmansur | Technical lead, QA engineer |
| Kunsakov Ansar | Developer, tester, demonstrator |

Project work includes the Rust library and CLI, web experience, sign-in example, tests and specification. See [project history](https://github.com/AmanbaiulyAbussagit/qoltanba/commits/main/) and [Provenance](#provenance), including the AI disclosure.

## 2. Project description

A service may need evidence that someone controls the Orchard receiver of a withdrawal address, not visibility into their transaction history. Qoltanba lets a user sign a specific message instead of making a payment. A relying party can issue a short-lived challenge and verify the reply without connecting to the chain. Wallet developers can reproduce the protocol from the Rust code, specification and test vectors.

| Start here | What it does |
|---|---|
| [`crates/core`](crates/core) | Circuit, signing, verification, text encoding and site index derivation |
| [`crates/cli`](crates/cli) | Local test wallet and message tools |
| [`crates/wasm`](crates/wasm) · [`web`](web) | Rust bindings and three-language interface with a dedicated worker |
| [`examples/login`](examples/login) | Local challenge, session and replay demonstration using Node built-ins |
| [`vectors`](vectors) | 19 primary and 15 edge vectors with expected outcomes |

## 3. Zcash integration

[ZIP 304](https://zips.z.cash/zip-0304) is a Sapling draft. The discussion of [Orchard address signatures](https://github.com/zcash/zips/pull/1154#issuecomment-3792902370) motivated this **independent prototype**, not an assigned ZIP, network upgrade or official wallet feature.

The signer uses `orchard` 0.16.0, [ZIP 32](https://zips.z.cash/zip-0032), [ZIP 316](https://zips.z.cash/zip-0316), a dedicated Halo 2 circuit and RedPallas. A proof binds a randomized signing key to the Orchard receiver. The signature binds the signed message, complete encoded address and proof. The 4,384-byte binary payload includes a 4,288-byte proof. Only the Orchard receiver is proven, even when the address includes other receivers.

- The verifier receives **public text and an address**. No spending key, viewing key, balance or transaction history is required. Never sign secrets.
- The login client derives an address for the browser host. **This is wallet policy**, not enforced by the verifier. Another client may reuse addresses. Network metadata, timing or shared identifiers can still link accounts.
- The default site index now uses all 88 bits (v2). A returning CLI user must select `--site-version 1` for an old v1 account. The signature format remains v1. See [derivation and migration](docs/spec.md#wallet-policy-per-site-addresses).

### What stays private and who can access it

| | What | Who can access it |
|---|---|---|
| **Seen by the verifier** | The address (its visible receivers and network), the message, the proof and the signature | The verifier, and anyone the signed text is passed to: they can keep and redistribute it indefinitely. Only the Orchard receiver is proven, not a person's identity, other receivers or funds. |
| **Not disclosed** | Spending key, viewing key, balance, transaction history | No one: verification needs none of them and no chain access. The recovery phrase stays in the browser worker or the CLI's local file. |
| **Can link accounts** | Network metadata (IP address, connection), timing, reuse of the same address, cookies, the message itself | The server, the network transport and the OS see connection metadata. Reusing an address is observable; per-site addresses are wallet policy, not enforced by the verifier. |

Details, retention limits and trust decisions: [docs/privacy.md](docs/privacy.md).

## 4. Installation

The quick start above runs the full demo. To build the optional CLI use Rust 1.100.1 with Cargo and an OS linker (on Windows, Visual Studio Build Tools or a compatible GNU toolchain):

```sh
cargo build --release --locked -p qoltanba-cli
```

To regenerate the checked-in web package from source:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
node scripts/build-web.mjs
```

The script remaps local build paths. Dependencies are pinned in `Cargo.lock`. For a static **sign/verify-only** deployment, serve the contents of `web/` over HTTPS with `.wasm` served as `application/wasm` and `.mjs` as JavaScript. Do not expose the loopback demo server publicly.

## 5. Running the project

### Browser walkthrough

1. On `/`, click **Verify → Insert an example**. Expect **Valid**. Click **Change one letter** and expect **Not valid**.
2. Click **Sign → Create a test wallet**, write a non-sensitive message, sign and check it. Generating the proof can take several seconds. No external service is involved.
3. Click **Try Sign in with Zcash**. Inspect the domain, nonce and deadline. Use the test wallet button, then **Sign in**. This page creates its own temporary wallet.
4. Click **Send the same signature again**. The server refuses the replay. **Sign out** ends the session; **Forget test wallet** terminates the wallet worker. Reloading also discards this wallet, not a live server session.

Set `PORT` if 8787 is occupied. A different port also changes the site address. The challenge lasts five minutes; sessions last 15 minutes. Restarting clears the local server state.

### CLI walkthrough

Run in a private directory using the built executable. The following commands assume you are at the repository root. Use new filenames on a second run; the CLI refuses to overwrite files. Do not share the generated wallet file.

```sh
target/release/qoltanba new --out phrase.txt
target/release/qoltanba address --phrase phrase.txt
target/release/qoltanba sign --phrase phrase.txt --index 0 --message "Zcash Build Weekend" --out signed.txt
target/release/qoltanba verify signed.txt
```

To sign in with the CLI, open the CLI section on `/login/`, save the challenge to `login.txt` in the working directory, check the host **yourself**, then run within five minutes:

```sh
target/release/qoltanba sign --phrase phrase.txt --site 127.0.0.1:8787 --message-file login.txt --out signed-login.txt
```

Paste the contents of `signed-login.txt` into the signed-text field. For a recognized login first line, the CLI requires a matching `--site`, a `Domain` line naming the same host and, if the text has a `Network` line, the network being signed for; this is not proof of a website's identity. Remove test wallet and signed files when finished.

## 6. Testing

| Command | Expected scope |
|---|---|
| `cargo test --release --locked` | 42 tests on Linux; three extra Windows-only console tests are defined. Includes circuit checks, parameter recomputation, malformed data, CLI and site index migration. |
| `cargo fmt --all -- --check` | Rust formatting |
| `cargo clippy --release --all-targets --locked -- -D warnings` | Rust lints |
| `node --test` | 31 tests: 29 self-contained, one CLI/WASM interoperability check when the native CLI exists, one optional Zingo PC comparison. Missing optional components are reported as skips. |
| `npm run test:browser` | Chromium: local signing, tampering, login, replay, network failure recovery, logout, wallet removal, mobile layouts in three languages. |

Browser test setup only (the server itself has no npm runtime dependencies):

```sh
npm ci --ignore-scripts
npx playwright-core install chromium
npm run test:browser
```

Alternatively set `CHROMIUM_PATH` to a trusted installed Chromium executable. The [CI workflow](.github/workflows/test.yml) covers Linux, macOS, Windows, a fresh WASM build and a separate Chromium job.

**Optional Zingo comparison:** use a trusted ABI-compatible Zingo PC `native.node`, not a wallet backup. Set `ZINGO_NATIVE` to its absolute path. The Windows x64 3.1.1 digest is pinned in [the test](tests/zingo.test.mjs); for another build set `ZINGO_SHA256` to an independently verified digest. Run `node --test tests/zingo.test.mjs`. It generates a temporary test wallet and compares addresses, not wallet support for Qoltanba signatures. A recorded passing run against the official Zingo PC 3.1.1 release, and a second against a build from source, are in [docs/interop.md](docs/interop.md).

## 7. Project limitations

- No independent cryptographic audit or official standard. Never rely on this prototype for funds, important accounts or personal identity checks.
- No upstream wallet integration. The example uses disposable browser wallets or a separate CLI, not a wallet extension.
- The example server is single-process and in-memory. A global local request budget is not a production abuse-control system. Verification is synchronous. See [privacy, retention and deployment limits](docs/privacy.md).
- The CLI can parse mainnet addresses, but that is not a recommendation to use a funded wallet. The browser signer and login demo use testnet; no network transaction is sent.

### Provenance

Work began before the event on 17–18 December 2026 in our earlier version, SteplerThePartisan/qoltanba (its last commit, [`00e4168`](https://github.com/AmanbaiulyAbussagit/qoltanba/tree/00e4168dab3dcd770f413c22503e511a834339b1), is part of this repository's history), including the circuit, library, CLI, web example and vectors. This repository continues it.

During Zcash Build Weekend, 19–20 December 2026 (see [project history](https://github.com/AmanbaiulyAbussagit/qoltanba/commits/main/)):

- v2 site addresses using all 88 bits of the diversifier index, a bounded login server, a private signing worker and Chromium browser tests.
- Each sign-in text is bound to the browser that requested it, so someone who sees a live text cannot sign in with it or use it up.
- The CLI checks the `Domain` and `Network` lines of a sign-in text, like the browser worker.
- A recorded passing comparison with the Zingo PC 3.1.1 wallet engine ([docs/interop.md](docs/interop.md)).
- The example server checks the Node.js version at start; the local request budget no longer locks out an honest visitor; invalid paths return 404 instead of 500; the sign-in page no longer says a text expired when none was issued.

Claude Code assisted substantially with the original implementation, tests and documentation. OpenAI's coding assistant assisted with revisions, test automation, documentation and demo preparation. Review the code and limitations before adoption.

## 8. Demo

**Video:** https://t.me/zcashkz/595/1799

**Try it in about two minutes** (Node.js 22+, no install, no coins):

1. Run `node examples/login/server.mjs`. Expect two lines: `Signature page:  http://127.0.0.1:8787/` and `Sign-in example: http://127.0.0.1:8787/login/`.
2. Open the [signature page](http://127.0.0.1:8787/), click **Verify → Insert an example**. Expect **Valid**: “Signature verified for the Orchard receiver only.” Click **Change one letter**. Expect **Not valid**.
3. On the same page, click **Sign → Create a test wallet**, keep the default message or write a non-sensitive one, and click **Sign**. After a few seconds of “Making the proof” expect the signed text; **Check it** reports **Valid**.
4. Click **Try Sign in with Zcash →** (or open the [sign-in demo](http://127.0.0.1:8787/login/)). Expect a text naming `127.0.0.1:8787`, with its `Domain`, `Network: test`, nonce and deadline. Click **Sign with the test wallet**, then **Sign in**. Expect **You are signed in**, with the account address and **Visits: 1**.
5. Click **Send the same signature again**. Expect a refusal: “This text has been used already. Take a new one.” **Sign out** ends the session; **Forget test wallet** removes the wallet from the page.

**Zcash wallet interoperability:** the addresses match the official Zingo PC 3.1.1 wallet engine; see the [interoperability record](docs/interop.md).

## Licence

Project code: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option. Dependencies retain their own licences.
