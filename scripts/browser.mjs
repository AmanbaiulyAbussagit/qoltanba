// Real WASM, local server, throwaway wallets. No external requests or test data saved.
import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:http";
import { chromium } from "playwright-core";
import { createApp, loadCheck } from "../examples/login/server.mjs";
import { createLogin } from "../examples/login/login.mjs";

const probe = createServer().listen(0, "127.0.0.1");
await once(probe, "listening");
const { port } = probe.address();
await new Promise((resolve) => probe.close(resolve));
const domain = `127.0.0.1:${port}`;
const url = `http://${domain}`;
const login = createLogin({ domain, network: "test", check: await loadCheck() });
const server = createApp({ domain, login }).listen(port, "127.0.0.1");
await once(server, "listening");
let browser;
try {
  browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
  const page = await browser.newPage({ locale: "en-US" });
  page.setDefaultTimeout(90_000);
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.route("**/*", (route) => {
    if (route.request().url().startsWith(`${url}/`)) return route.continue();
    errors.push("external request");
    return route.abort();
  });
  await page.goto(`${url}/`);
  await page.click("#example");
  await page.waitForSelector("#result .good");
  await page.click("#tamper");
  await page.waitForSelector("#result .bad");
  await page.click("[data-language=kk]");
  assert.equal(await page.innerText(".stamp"), "Жарамсыз");
  await page.click("[data-language=ru]");
  await page.click("#new-wallet");
  const example = "Қолтаңба: Русский English 123";
  await page.fill("#message", example);
  await page.click("#sign");
  await page.waitForSelector("#signed-box");
  await page.click("#check-this");
  await page.waitForSelector("#result .good");
  assert.equal(await page.innerText(".message"), example);
  await page.fill("#message", "example.org wants you to sign in with your Zcash address.");
  await page.click("#sign");
  await page.waitForSelector("#sign-error:not([hidden])");
  assert.ok(await page.isHidden("#signed-box"));
  console.log("PASS verify, tamper, languages, live signing, reject misplaced login text");

  await page.route("**/api/me", (route) => route.abort(), { times: 1 });
  await page.click("#try-login");
  await page.waitForSelector("#retry");
  assert.ok(await page.innerText("#error"));
  await page.route("**/api/challenge", (r) => r.fulfill({ status: 503, body: "unavailable" }), { times: 1 });
  await page.click("#retry");
  await page.waitForSelector("#retry:enabled");
  // No text was issued, so the page must not say that one has expired (only the error and "Try again").
  await page.waitForTimeout(1100);
  assert.equal(await page.textContent("#countdown"), "");
  await page.click("#retry");
  await page.waitForFunction(() => document.querySelector("#text").textContent.includes("Nonce:"));
  // The text is bound to this browser by an HttpOnly cookie: sent with the sign-in, unreadable by page scripts.
  assert.ok((await page.context().cookies()).some((c) => c.name === "pending" && c.httpOnly && c.path === "/api"));
  assert.equal(await page.evaluate(() => document.cookie), "");
  await page.click("#demo");
  await page.waitForFunction(() => document.querySelector("#signed").value.length > 1000);
  assert.equal(await page.evaluate(() => sessionStorage.getItem("demo-wallet")), null);
  await page.click("#login");
  await page.waitForSelector("#in");
  assert.equal(await page.innerText("#visits"), "1");
  await page.click("#replay");
  await page.waitForSelector("#error:not(:empty)");
  assert.match(await page.innerText("#error"), /уже использован/);
  console.log("PASS recovery from offline session and 503 challenge, real login, replay blocked");
  await page.route("**/api/logout", (r) => r.abort(), { times: 1 });
  await page.click("#logout");
  await page.waitForSelector("#retry");
  assert.ok(await page.isVisible("#in"));
  await page.click("#retry");
  await page.waitForSelector("#out");
  await page.click("#forget");
  await page.waitForSelector("#notice:not(:empty)");
  assert.ok(await page.isHidden("#forget"));
  assert.deepEqual(await page.evaluate(async () => (await fetch("/api/me")).json()), {});
  await page.setViewportSize({ width: 360, height: 740 });
  for (const path of ["/", "/login/"]) {
    await page.goto(url + path);
    for (const language of ["en", "kk", "ru"]) {
      await page.click(`[data-language=${language}]`);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `${path} ${language}`);
    }
  }
  assert.deepEqual(errors, []);
  console.log("PASS sign-out failure, retry, forget, mobile layout, no uncaught errors or external requests");
} finally {
  await browser?.close();
  server.close();
}
