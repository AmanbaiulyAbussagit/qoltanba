import assert from "node:assert/strict";
import { test } from "node:test";
import { createState, REQUESTS_PER_MINUTE, SESSION_SECONDS } from "../examples/login/state.mjs";
import { createLogin } from "../examples/login/login.mjs";

function setup() {
  const clock = { time: 0 };
  const state = createState({ now: () => clock.time, limit: 2, requestsPerMinute: 2 });
  const enter = (address, previous) => state.signIn(previous, () => ({ address }));
  return { state, enter, clock };
}

test("rotate session, expire at boundary, drop old visits and allow logout", () => {
  const { state, enter, clock } = setup();
  const a = enter("a");
  const b = enter("a", a.id);
  assert.notEqual(a.id, b.id);
  assert.deepEqual(state.account(a.id), {});
  clock.time = SESSION_SECONDS * 1000 - 1;
  assert.equal(state.account(b.id).visits, 2);
  clock.time++;
  assert.deepEqual(state.account(b.id), {});
  clock.time = 3600_000;
  const after = enter("a");
  assert.equal(after.data.visits, 1);
  state.logout(after.id);
  assert.deepEqual(state.account(after.id), {});
});

test("bounded tables retain counters for every active account", () => {
  const { state, enter } = setup();
  const a = enter("a");
  const b = enter("b");
  assert.throws(() => enter("c"), { code: "busy" });
  const c = enter("c", b.id);
  assert.deepEqual(state.account(b.id), {});
  state.logout(c.id);
  enter("d");
  assert.deepEqual(state.account(a.id), a.data);
});

test("local request budget recovers at the minute boundary", () => {
  const { state, clock } = setup();
  state.admit(); state.admit();
  assert.throws(() => state.admit(), { code: "busy" });
  clock.time = 60_000;
  state.admit();
});

test("the default budget is out of reach of a person clicking through the demo", () => {
  assert.equal(REQUESTS_PER_MINUTE, 120);
  let time = 0;
  const state = createState({ now: () => time });
  // Forty quick requests (the audit's curl loop) and then some: one every half second for a minute.
  for (let i = 0; i < REQUESTS_PER_MINUTE; i++, time += 499) state.admit();
  assert.throws(() => state.admit(), { code: "busy" });
});

test("a sign-in text is screened without a proof check, and the screen agrees with verify", () => {
  let checks = 0;
  const login = createLogin({ domain: "test.example", network: "test", check(message) {
    checks++;
    return { message, network: "test", address: "example" };
  }});
  const { text, client } = login.challenge();
  const other = login.challenge().client;
  assert.throws(() => login.screen("hello", client), { code: "domain" });
  assert.throws(() => login.screen("Domain: test.example\nNonce: nothing", client), { code: "unknown" });
  // Issued to another browser, or to nobody in particular: as unknown as a text that was never issued.
  const oneOff = client.slice(0, -1) + (client.endsWith("A") ? "B" : "A");
  for (const stranger of [undefined, "", other, client.slice(1), oneOff])
    assert.throws(() => login.verify(text, stranger), { code: "unknown" });
  login.screen(text, client);
  login.screen(text.replaceAll("\n", "\r\n"), client);
  assert.equal(checks, 0);
  login.verify(text, client);
  assert.equal(checks, 1);
  assert.throws(() => login.screen(text, client), { code: "used" });
});

test("expiry during a check still rejects the login", () => {
  let time = 0;
  const login = createLogin({ domain: "test.example", network: "test", now: () => time, check(message) {
    time += 300_000;
    return { message, network: "test", address: "example" };
  }});
  const { text, client } = login.challenge();
  assert.throws(() => login.verify(text, client), { code: "expired" });
});
