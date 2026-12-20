// node --test
// The browser library against the vectors, and the sign-in example with real signatures.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { after, before, test } from "node:test";
import { createLogin } from "../examples/login/login.mjs";
import { createApp, loadCheck, NODE_MAJOR } from "../examples/login/server.mjs";
import { createState } from "../examples/login/state.mjs";
import { TEXTS as LOGIN_TEXTS } from "../examples/login/public/texts.mjs";
import { EXAMPLE } from "../web/example.mjs";
import { DemoSigner, demo_address, demo_phrase, demo_site_address } from "../web/pkg/qoltanba_wasm.js";
import { REASONS, TEXTS } from "../web/texts.mjs";

const read = (path) => readFile(new URL(`../${path}`, import.meta.url), "utf8");
const check = await loadCheck();
const signer = new DemoSigner();
const phrase = demo_phrase();
const vectorsText = await read("vectors/vectors.json");
const { vectors } = JSON.parse(vectorsText);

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

const edge = JSON.parse(await read("vectors/edge-cases.json"));

test("WebAssembly has the same verifying key as the native build, and agrees on every corner case", () => {
  // The vectors were written by the native library on x86-64; this is the same code compiled for wasm32.
  assert.equal(signer.checker().fingerprint(), JSON.parse(vectorsText).verifying_key);
  assert.equal(edge.verifying_key, JSON.parse(vectorsText).verifying_key);
  for (const vector of edge.vectors) {
    if (vector.valid) {
      const { address, network, message, unproven, hidden } = check(vector.signed_text);
      assert.deepEqual(
        [address, network, message, unproven, hidden],
        [vector.address, vector.network, vector.message, vector.unproven.join(","), vector.hidden.join(",")],
        vector.name,
      );
    } else {
      assert.throws(() => check(vector.signed_text), { message: vector.error }, vector.name);
      assert.ok(REASONS[vector.error], `the page has no words for: ${vector.error}`);
    }
  }
});

test("the checker a signer hands out answers like a new one", () => {
  const reused = signer.checker();
  for (const vector of [...vectors, ...edge.vectors]) {
    if (vector.valid) assert.equal(reused.check(vector.signed_text).address, vector.address, vector.name);
    else assert.throws(() => reused.check(vector.signed_text), { message: vector.error }, vector.name);
  }
});

test("the demo signer refuses to sign a recovery phrase, and the page has words for it", () => {
  const address = demo_address(phrase, 0);
  for (const message of [demo_phrase(), phrase, `my words:\n${phrase.split(" ").map((w, i) => `${i + 1}. ${w}`).join("\n")}`]) {
    assert.throws(() => signer.sign(phrase, address, message), (error) => {
      assert.equal(REASONS[error.message], "bad-phrase-message", error.message);
      return true;
    });
  }
  assert.ok(TEXTS["bad-phrase-message"]);
});

test("native CLI and WASM agree on site addresses and signed text when the CLI is built", async (t) => {
  const { existsSync } = await import("node:fs");
  const { execFileSync } = await import("node:child_process");
  const { mkdtempSync, writeFileSync, rmSync } = await import("node:fs");
  const { tmpdir } = await import("node:os");
  const { fileURLToPath } = await import("node:url");
  const binary = fileURLToPath(new URL(`../target/release/qoltanba${process.platform === "win32" ? ".exe" : ""}`, import.meta.url));
  if (!existsSync(binary)) return t.skip("target/release/qoltanba is not built: cargo build --release -p qoltanba-cli");
  const folder = mkdtempSync(`${tmpdir()}/qoltanba-`);
  try {
    const derive = (args) => execFileSync(binary, ["address", "--phrase", "-", ...args], { input: phrase, encoding: "utf8" }).trim();
    const current = derive(["--site", "forum.example"]);
    assert.equal(current, demo_site_address(phrase, "forum.example"));
    assert.notEqual(current, derive(["--site", "forum.example", "--site-version", "1"]));
    const message = "Қолтаңба \u202E001\u202C — WebAssembly → native";
    writeFileSync(`${folder}/signed.txt`, signer.sign(phrase, demo_address(phrase, 3), message));
    const shown = execFileSync(binary, ["verify", `${folder}/signed.txt`], { encoding: "utf8" });
    assert.match(shown, /^VALID/);
    assert.match(shown, /<U\+202E>001<U\+202C>/);
    writeFileSync(`${folder}/changed.txt`, signer.sign(phrase, demo_address(phrase, 3), "one").replace("one", "two"));
    assert.throws(() => execFileSync(binary, ["verify", `${folder}/changed.txt`], { stdio: "pipe" }), (error) => error.status === 1);
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});

test("the page keeps its safety rules: worker only, no outside address, the same CSP, words for every state", async () => {
  const app = await read("web/app.mjs");
  // Proving and checking happen in the worker: the page itself never loads the library.
  assert.doesNotMatch(app, /pkg\//);
  assert.match(await read("web/common.mjs"), /new Worker\(new URL\("\.\/worker\.mjs"/);
  for (const file of ["web/index.html", "web/app.mjs", "web/common.mjs", "web/worker.mjs", "web/texts.mjs", "web/style.css"])
    // The one http:// allowed is the name of the SVG namespace in the icon, which is not an address to load.
    assert.doesNotMatch((await read(file)).replaceAll("xmlns='http://www.w3.org/2000/svg'", ""), /https?:\/\//, file);
  assert.match(
    await read("web/index.html"),
    /content="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'self'; style-src 'self'; img-src data:; base-uri 'none'; form-action 'none'"/,
  );
  // Stranger's text is never parsed as markup.
  assert.doesNotMatch(app, /innerHTML|outerHTML|insertAdjacentHTML|document\.write/);
  // Every key the script asks for exists in three languages.
  for (const [, key] of app.matchAll(/\b(?:t|fill)\("([^"]+)"/g)) assert.ok(TEXTS[key]?.length === 3, key);
  for (const key of ["hint-empty", "sign-time", "signing-now", "elapsed", "signed-in", "hidden-warning", "copy-address", "whole-address"])
    assert.ok(TEXTS[key], key);
});

test("a demo wallet signs and has another address on every site", () => {
  const address = demo_address(phrase, 0);
  assert.equal(check(signer.sign(phrase, address, "сәлем")).message, "сәлем");
  assert.notEqual(demo_site_address(phrase, "a.example"), demo_site_address(phrase, "b.example"));
  assert.equal(demo_site_address(phrase, "a.example"), demo_site_address(phrase, "A.example"));
  assert.throws(() => signer.sign(phrase, demo_address(demo_phrase(), 0), "hi"), /does not own/);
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
const nonceOf = (text) => /^Nonce: (.+)$/m.exec(String(text))?.[1];
const site = (options = {}) => {
  const clock = { time: Date.parse("2026-12-19T10:00:00Z") };
  const raw = createLogin({ domain: "forum.example", network: "test", check, now: () => clock.time, ...options });
  // An honest browser: it keeps the secret of every text it was given and sends it back with that text.
  const secrets = new Map();
  const login = {
    challenge() {
      const issued = raw.challenge();
      secrets.set(nonceOf(issued.text), issued.client);
      return issued;
    },
    verify: (signed) => raw.verify(signed, secrets.get(nonceOf(signed))),
  };
  return { clock, login, raw };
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

test("sign in: a verified mainnet signature cannot open a testnet account", () => {
  const proof = vectors.find((v) => v.valid && v.network === "main");
  // Run the real checker and isolate network policy from domain and nonce parsing.
  const { login } = site({ check: () => check(proof.signed_text) });
  refuses(login, login.challenge().text, "network");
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

test("sign in: a stranger who sees the text cannot use it, even with a valid signature of their own", () => {
  const { raw } = site();
  const { text, client } = raw.challenge();
  const own = demo_phrase();
  const theirs = signer.sign(own, demo_site_address(own, "forum.example"), text);
  // The signature is valid: only the binding to the browser that asked for the text stops it.
  assert.equal(check(theirs).message, text);
  for (const stranger of [undefined, raw.challenge().client])
    assert.throws(() => raw.verify(theirs, stranger), { code: "unknown" });
  assert.deepEqual(raw.verify(sign(text), client), { address });
});

test("sign in: capacity never evicts a live challenge; expired slots can be reused", () => {
  const { login, clock } = site({ capacity: 2 });
  const old = login.challenge().text;
  login.challenge();
  assert.throws(() => login.challenge(), { code: "busy" });
  assert.deepEqual(login.verify(sign(old)), { address });
  clock.time += 300_000;
  assert.notEqual(login.challenge().text, old);
});

// ---- The example server ----

async function start(options = {}) {
  // The domain has the port in it, so the port is chosen first.
  const { createServer } = await import("node:http");
  const probe = createServer().listen(0, "127.0.0.1");
  await new Promise((ok) => probe.once("listening", ok));
  const domain = `127.0.0.1:${probe.address().port}`;
  await new Promise((ok) => probe.close(ok));
  const app = createApp({ domain, login: createLogin({ domain, network: "test", check }), ...options });
  // Making a proof in WebAssembly blocks this process, server and client alike, for several seconds. On a slow machine that
  // outlasts Node's 5 s keep-alive, and the server closes the connection that fetch is about to use again ("fetch failed").
  app.keepAliveTimeout = 120_000;
  await new Promise((ok) => app.listen(domain.split(":")[1], "127.0.0.1", ok));
  return { app, origin: `http://${domain}` };
}

let server;
let origin;
before(async () => ({ app: server, origin } = await start()));
after(() => server.close());
const postTo = (to, path, body, headers = {}) => fetch(to + path, { method: "POST", body, headers: { origin: to, ...headers } });
const post = (path, body, headers) => postTo(origin, path, body, headers);

/** A client that keeps its cookies like a browser: each one gets its own jar. */
function browser(at = origin) {
  const jar = new Map();
  const send = async (path, options = {}) => {
    const cookie = [...jar].map(([name, value]) => `${name}=${value}`).join("; ");
    const response = await fetch(at + path, { ...options, headers: { origin: at, ...(cookie && { cookie }) } });
    for (const line of response.headers.getSetCookie()) {
      const [, name, value] = /^([^=]+)=([^;]*)/.exec(line);
      if (/Max-Age=0(?:;|$)/.test(line)) jar.delete(name);
      else jar.set(name, value);
    }
    return response;
  };
  return {
    jar,
    get: (path) => send(path),
    post: (path, body) => send(path, { method: "POST", body }),
    challenge: async () => (await send("/api/challenge", { method: "POST" })).json(),
  };
}

test("server: sign in, be recognised, sign out", async () => {
  const visitor = browser();
  const issued = await visitor.post("/api/challenge");
  const data = await issued.json();
  // The secret that binds the text to this browser is in an HttpOnly cookie, never in what the page can read.
  assert.deepEqual(Object.keys(data).sort(), ["expires", "text"]);
  const [pending] = issued.headers.getSetCookie();
  assert.match(pending, /^pending=[\w-]{43}; HttpOnly; SameSite=Strict; Path=\/api; Max-Age=(29\d|300)$/);
  const signed = sign(data.text);
  const response = await visitor.post("/api/login", signed);
  assert.equal(response.status, 200);
  assert.equal(response.headers.get("cache-control"), "no-store");
  const [session, cleared] = response.headers.getSetCookie();
  assert.match(session, /^session=[\w-]{43}; HttpOnly; SameSite=Strict; Path=\/; Max-Age=900$/);
  assert.equal(cleared, "pending=; HttpOnly; SameSite=Strict; Path=/api; Max-Age=0");
  assert.deepEqual([...visitor.jar.keys()], ["session"]);
  const me = async () => (await visitor.get("/api/me")).json();
  const account = await me();
  assert.equal(account.address, address);
  assert.equal(account.visits, 1);
  assert.ok(account.expires > Date.now());
  assert.deepEqual(await (await visitor.post("/api/login", signed)).json(), { code: "used", message: "This text has been used already." });
  await visitor.post("/api/logout");
  assert.deepEqual(await me(), {});
});

test("server: a text signs in only the browser that asked for it", async () => {
  const a = browser();
  const { text } = await a.challenge();
  // B saw A's text and signs it with an address of B's own: a valid signature, from another browser.
  const own = demo_phrase();
  const theirs = signer.sign(own, demo_site_address(own, new URL(origin).host), text);
  assert.equal(check(theirs).message, text);
  const b = browser();
  const refused = async (client) => {
    const response = await client.post("/api/login", theirs);
    assert.equal(response.status, 400);
    assert.equal((await response.json()).code, "unknown");
  };
  await refused(b); // no cookie at all
  await b.challenge();
  await refused(b); // the cookie of another text
  assert.deepEqual(await (await b.get("/api/me")).json(), {});
  // The text is still A's to use.
  const response = await a.post("/api/login", sign(text));
  assert.equal(response.status, 200);
  assert.equal((await response.json()).address, address);
});

test("server: an older Node.js is told plainly what it needs, and nothing starts", async () => {
  const { spawnSync } = await import("node:child_process");
  const { fileURLToPath } = await import("node:url");
  assert.equal(JSON.parse(await read("package.json")).engines.node, `>=${NODE_MAJOR}`);
  const start = (version) => {
    const pretend = `Object.defineProperty(process.versions, "node", { value: "${version}" })`;
    return spawnSync(process.execPath, [`--import=data:text/javascript,${encodeURIComponent(pretend)}`, fileURLToPath(new URL("../examples/login/server.mjs", import.meta.url))], {
      encoding: "utf8", timeout: 30_000, env: { ...process.env, PORT: "0" },
    });
  };
  for (const version of ["20.11.0", "21.7.3", "8.0.0"]) {
    const run = start(version);
    assert.equal(run.status, 1, version);
    assert.equal(run.stdout, "", version);
    assert.match(run.stderr, new RegExp(`needs Node\.js ${NODE_MAJOR} or newer, but this is Node\.js ${version.replaceAll(".", "\.")}\.`), version);
  }
});

test("server: refuses other origins, long bodies and paths outside its folders", async () => {
  assert.equal((await post("/api/challenge", undefined, { origin: "http://evil.example" })).status, 403);
  assert.equal((await post("/api/login", "x".repeat(20_000))).status, 400);
  for (const path of [
    "/..%2fCargo.toml", "/login/..%2fserver.mjs", "/%2e%2e%5ccrates%5ccore%5csrc%5clib.rs", "/%", "/nothing.html",
    "/index.html%00.css", "/login/%00index.html", "/%00", "/api/me%00",
  ])
    assert.equal((await fetch(origin + path)).status, 404, path);
  for (const path of ["/", "/login/", "/pkg/qoltanba_wasm_bg.wasm"]) assert.equal((await fetch(origin + path)).status, 200, path);
});

test("server: forty quick challenges in a row are all served", async () => {
  for (let i = 0; i < 40; i++) assert.equal((await post("/api/challenge")).status, 200, `request ${i + 1}`);
});

test("server: junk sign-in posts are refused without using up the request budget", async () => {
  const { app, origin: small } = await start({ state: createState({ requestsPerMinute: 2 }) });
  try {
    const visitor = browser(small);
    const { text } = await visitor.challenge();
    // Another site, an unknown nonce, no text at all, the right text from a browser that did not ask for it:
    // none of them reaches the proof check or the budget.
    for (const junk of [text.replace("Domain: ", "Domain: x"), text.replace(/Nonce: .+/, "Nonce: none"), "", "hello"]) {
      const response = await visitor.post("/api/login", junk);
      assert.equal(response.status, 400, junk);
    }
    assert.equal((await postTo(small, "/api/login", text)).status, 400);
    // One slot of two is left: the text's own sign-in passes, and only then is the budget spent.
    assert.equal((await visitor.post("/api/login", sign(text))).status, 200);
    assert.equal((await postTo(small, "/api/challenge")).status, 429);
  } finally {
    app.close();
  }
});
