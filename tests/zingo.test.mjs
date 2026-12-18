// ZINGO_NATIVE=path\to\native.node node --test tests/zingo.test.mjs
//
// The addresses of the official Zingo PC engine (zingolib) against Qoltanba's, for the public test phrase.
// The engine is the file resources/app.asar.unpacked/build/native.node of the Zingo PC 3.1.1 release
// (SHA-256 fa79122ea534de993157199f5c28cc7c7967a20be88738944c8d27a558c1b07b on Windows x64); it is not part of
// this repository, so without ZINGO_NATIVE the test is skipped. No server is given, so the engine works offline
// and sends nothing. Its wallet lives in a temporary folder that is removed at the end.
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { test } from "node:test";
import { loadCheck } from "../examples/login/server.mjs";
import { DemoSigner, demo_address } from "../web/pkg/qoltanba_wasm.js";

// The public test phrase of vectors/vectors.json. Never send money to it.
const PHRASE =
  "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon art";

test("Zingo derives the same addresses, and Qoltanba signs for each of them", { skip: !process.env.ZINGO_NATIVE && "set ZINGO_NATIVE to the native.node of Zingo PC" }, async () => {
  const check = await loadCheck();
  const signer = new DemoSigner();
  const engine = createRequire(import.meta.url)(process.env.ZINGO_NATIVE);
  const folder = mkdtempSync(`${tmpdir()}/zingo-compat-`);
  try {
    assert.equal(engine.set_wallet_base_dir(folder), true);
    engine.init_from_seed(PHRASE, 3_000_000, "", "test", "Medium", 1, "qoltanba-compat");
    const addresses = JSON.parse(await engine.get_unified_addresses());
    addresses.push(JSON.parse(await engine.create_new_unified_address("o")));
    addresses.push(JSON.parse(await engine.create_new_unified_address("oz")));
    assert.equal(addresses.length, 3);
    for (const { address_index: index, has_sapling: sapling, encoded_address: zingo } of addresses) {
      // An address with only an Orchard receiver is the same text, character by character.
      if (!sapling) assert.equal(demo_address(PHRASE, index), zingo, `address ${index}`);
      // Any address Zingo shows can be signed for, and the Sapling part is reported as not proven.
      const checked = check(signer.sign(PHRASE, zingo, `Zingo address ${index}`));
      assert.equal(checked.address, zingo);
      assert.equal(checked.unproven, sapling ? "Sapling" : "");
    }
  } finally {
    engine.deinitialize?.();
    rmSync(folder, { recursive: true, force: true });
  }
});
