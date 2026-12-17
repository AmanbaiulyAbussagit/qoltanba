// node --test
// The browser library against the vectors, and the sign-in example with real signatures.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { after, before, test } from "node:test";
import { createLogin } from "../examples/login/login.mjs";
import { createApp, loadCheck } from "../examples/login/server.mjs";
import { TEXTS as LOGIN_TEXTS } from "../examples/login/public/texts.mjs";
import { EXAMPLE } from "../web/example.mjs";
import { DemoSigner, demo_address, demo_phrase, demo_site_address } from "../web/pkg/qoltanba_wasm.js";
import { REASONS, TEXTS } from "../web/texts.mjs";

const read = (path) => readFile(new URL(`../${path}`, import.meta.url), "utf8");
const check = await loadCheck();
const signer = new DemoSigner();
const phrase = demo_phrase();
const { vectors, phrase: vectorPhrase } = JSON.parse(await read("vectors/vectors.json"));

test("every vector gives the expected answer in WebAssembly", () => {
  for (const vector of vectors) {
    if (vector.valid) {
      const { address, network, message, unproven } = check(vector.signed_text);
      assert.deepEqual([address, network, message, unproven], [vector.address, vector.network, vector.message, vector.unproven.join(",")], vector.name);
    } else {
      assert.throws(() => check(vector.signed_text), { message: vector.error }, vector.name);
      assert.ok(REASONS[vector.error], `the page has no words for: ${vector.error}`);
    }
  }
});

test("a demo wallet signs and has another address on every site", () => {
  const address = demo_address(phrase, 0);
  assert.equal(check(signer.sign(phrase, address, "сәлем")).message, "сәлем");
  assert.notEqual(demo_site_address(phrase, "a.example"), demo_site_address(phrase, "b.example"));
  assert.equal(demo_site_address(phrase, "a.example"), demo_site_address(phrase, "A.example"));
  assert.throws(() => signer.sign(phrase, demo_address(vectorPhrase, 0), "hi"), /does not own/);
});

test("the pages have every text in three languages", async () => {
  assert.ok(check(EXAMPLE));
  for (const [page, texts] of [["web/index.html", TEXTS], ["examples/login/public/index.html", LOGIN_TEXTS]]) {
    for (const [key, words] of Object.entries(texts)) assert.ok(words.length === 3 && words.every(Boolean), key);
    for (const [, key] of (await read(page)).matchAll(/data-t="([^"]+)"/g)) assert.ok(texts[key], `${page}: ${key}`);
  }
  // The page recognises the library's errors by their words, so a reason with other words would never be found.
  const library = await read("crates/core/src/lib.rs");
  for (const reason of Object.keys(REASONS)) assert.ok(library.includes(`=> "${reason}"`), reason);
  for (const reason of Object.values(REASONS)) assert.ok(TEXTS[reason], reason);
});

test("no page has a field for a recovery phrase", async () => {
  for (const page of ["web/index.html", "examples/login/public/index.html"])
    assert.doesNotMatch(await read(page), /<input|id="(phrase|seed)/);
});

// ---- Sign in ----

const address = demo_site_address(phrase, "forum.example");
const sign = (text, as = address) => signer.sign(phrase, as, text);
const site = (options = {}) => {
  const clock = { time: Date.parse("2026-12-19T10:00:00Z") };
  return { clock, login: createLogin({ domain: "forum.example", network: "test", check, now: () => clock.time, ...options }) };
};
const refuses = (login, signed, code) => assert.throws(() => login.verify(signed), { code });

test("sign in: an honest visitor gets in, once", () => {
  const { login } = site();
  const signed = sign(login.challenge().text);
  assert.deepEqual(login.verify(signed), { address });
  refuses(login, signed, "used");
});

test("sign in: a text with Windows line ends works", () => {
  const { login } = site();
  assert.deepEqual(login.verify(sign(login.challenge().text).replaceAll("\n", "\r\n")), { address });
});

test("sign in: a text for another site is refused", () => {
  const { login } = site();
  const other = site({ domain: "shop.example" }).login;
  refuses(login, sign(other.challenge().text), "domain");
});

test("sign in: a text that this site never issued is refused", () => {
  const { login } = site();
  refuses(login, sign(site().login.challenge().text), "unknown");
  refuses(login, "hello", "domain");
  refuses(login, undefined, "domain");
});

test("sign in: an expired text is refused", () => {
  const { login, clock } = site();
  const signed = sign(login.challenge().text);
  clock.time += 5 * 60_000 - 1;
  const late = sign(login.challenge().text);
  clock.time += 1;
  refuses(login, signed, "expired");
  assert.deepEqual(login.verify(late), { address });
});

test("sign in: an address of another network is refused", () => {
  const { login } = site();
  const mainnet = vectors.find((v) => v.network === "main").address;
  refuses(login, signer.sign(vectorPhrase, mainnet, login.challenge().text), "network");
});

test("sign in: a changed text or another address is refused, and the text still works for its owner", () => {
  const { login } = site();
  const { text } = login.challenge();
  const signed = sign(text);
  refuses(login, signed.replace("moves no money", "moves my money"), "signature");
  refuses(login, signed.replaceAll(address, demo_address(phrase, 5)), "signature");
  refuses(login, sign(text.replace("moves no money", "moves my money")), "changed");
  refuses(login, sign(`${text}\nNonce: other`), "changed");
  assert.deepEqual(login.verify(signed), { address });
});

test("sign in: asking for texts without end does not fill the memory, and newer texts survive", () => {
  const { login } = site();
  const old = login.challenge().text;
  for (let i = 0; i < 10_000; i += 1) login.challenge();
  refuses(login, sign(old), "unknown");
  assert.deepEqual(login.verify(sign(login.challenge().text)), { address });
});

// ---- The example server ----

let server;
let origin;
before(async () => {
  // The domain has the port in it, so the port is chosen first.
  const { createServer } = await import("node:http");
  const probe = createServer().listen(0, "127.0.0.1");
  await new Promise((ok) => probe.once("listening", ok));
  const domain = `127.0.0.1:${probe.address().port}`;
  await new Promise((ok) => probe.close(ok));
  origin = `http://${domain}`;
  server = createApp({ domain, login: createLogin({ domain, network: "test", check }) });
  await new Promise((ok) => server.listen(domain.split(":")[1], "127.0.0.1", ok));
});
after(() => server.close());
const post = (path, body, headers = {}) => fetch(origin + path, { method: "POST", body, headers: { origin, ...headers } });

test("server: sign in, be recognised, sign out", async () => {
  const { text } = await (await post("/api/challenge")).json();
  const response = await post("/api/login", sign(text));
  assert.equal(response.status, 200);
  const cookie = response.headers.get("set-cookie");
  assert.match(cookie, /HttpOnly; SameSite=Strict/);
  const session = { cookie: cookie.split(";")[0] };
  const me = async () => (await fetch(`${origin}/api/me`, { headers: session })).json();
  assert.deepEqual(await me(), { address, visits: 1 });
  assert.deepEqual(await (await post("/api/login", sign(text))).json(), { code: "used", message: "This text has been used already." });
  await post("/api/logout", undefined, session);
  assert.deepEqual(await me(), {});
});

test("server: refuses other origins, long bodies and paths outside its folders", async () => {
  assert.equal((await post("/api/challenge", undefined, { origin: "http://evil.example" })).status, 403);
  assert.equal((await post("/api/login", "x".repeat(20_000))).status, 400);
  for (const path of ["/..%2fCargo.toml", "/login/..%2fserver.mjs", "/%2e%2e%5ccrates%5ccore%5csrc%5clib.rs", "/%", "/nothing.html"])
    assert.equal((await fetch(origin + path)).status, 404, path);
  for (const path of ["/", "/login/", "/pkg/qoltanba_wasm_bg.wasm"]) assert.equal((await fetch(origin + path)).status, 200, path);
});
