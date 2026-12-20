# Interoperability with Zingo PC

[`tests/zingo.test.mjs`](../tests/zingo.test.mjs) loads the wallet engine of Zingo PC (zingolib, through its `native.node`), creates a fresh throwaway testnet wallet in a temporary folder, and asks Zingo for three unified addresses. For each one it checks that:

- an address with only an Orchard receiver is the same text, character by character, as Qoltanba's own derivation from the same recovery phrase;
- Qoltanba can sign for every address Zingo shows, and the verifier reports a Sapling receiver as not proven.

The engine runs offline: no server is given, so it sends nothing. The phrase is generated inside the test and is never printed. The output below contains no keys or recovery phrases.

This compares addresses. It does not show that Zingo PC can create or check Qoltanba signatures.

## Run of 20 December 2026

| | |
|---|---|
| Date | 2026-12-20 |
| Zingo PC | 3.1.1, release tag `zingo-pc-3.1.1-210` |
| zingo-pc commit | `f41bb77c68e77f292a023a5dc93b7614e275ae7b` |
| zingolib pinned by that commit | `0d1c32abfb7055814a7fe30e151b4e1d82ca3081` (`native/Cargo.lock`) |
| Qoltanba commit tested | `3b8badd3becea290f56cc05a4822aa213373db8a` |
| Machine | Windows 11 Pro x64, Node.js v22.24.0 |

### Check 1: official release binary

The engine comes from the official release archive.

| File | SHA-256 |
|---|---|
| `Zingo.PC-3.1.1-210-x64.zip` from the [GitHub release](https://github.com/zingolabs/zingo-pc/releases/tag/zingo-pc-3.1.1-210) | `53f6405afa4edb3824f54deb08df4299217e71b9b639af9e14811fe270addcc1`, equal to the digest GitHub publishes for the asset |
| `resources/app.asar.unpacked/build/native.node` inside it | `fa79122ea534de993157199f5c28cc7c7967a20be88738944c8d27a558c1b07b`, equal to the digest pinned in the test |

Command, with `ZINGO_SHA256` unset so the test enforces its pinned digest:

```sh
ZINGO_NATIVE=<absolute path>/native.node node --test tests/zingo.test.mjs
```

```
TAP version 13
# Subtest: Zingo derives the same addresses, and Qoltanba signs for each of them
ok 1 - Zingo derives the same addresses, and Qoltanba signs for each of them
  ---
  duration_ms: 21584.3181
  type: 'test'
  ...
1..1
# tests 1
# suites 0
# pass 1
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 21680.2501
```

### Check 2: Zingo PC built from source

The engine was built from a clone of zingo-pc at the same commit, `f41bb77c`, by following its README (`yarn setup`, then `yarn build`), with Rust 1.100.1 stable. The source was not modified.

| File | SHA-256 |
|---|---|
| `build/native.node` | `3f621f72e8909d507e0c943048520e52682d92b4fafadb6765b5f9f945654fb7` |

This build is not byte-identical to the release binary, so with only `ZINGO_NATIVE` set the test stops at its digest check (`unexpected Zingo binary`), before any address is compared. The run below sets `ZINGO_SHA256` to the digest of this local build, as the README describes for another build:

```sh
ZINGO_SHA256=3f621f72e8909d507e0c943048520e52682d92b4fafadb6765b5f9f945654fb7 \
ZINGO_NATIVE=<absolute path>/build/native.node node --test tests/zingo.test.mjs
```

```
TAP version 13
# Subtest: Zingo derives the same addresses, and Qoltanba signs for each of them
ok 1 - Zingo derives the same addresses, and Qoltanba signs for each of them
  ---
  duration_ms: 22258.4874
  type: 'test'
  ...
1..1
# tests 1
# suites 0
# pass 1
# fail 0
# cancelled 0
# skipped 0
# todo 0
# duration_ms 22349.3726
```
