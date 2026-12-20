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
  const { text } = login.challenge();
  assert.throws(() => login.screen("hello"), { code: "domain" });
  assert.throws(() => login.screen("Domain: test.example\nNonce: nothing"), { code: "unknown" });
  login.screen(text);
  login.screen(text.replaceAll("\n", "\r\n"));
  assert.equal(checks, 0);
  login.verify(text);
  assert.throws(() => login.screen(text), { code: "used" });
});

test("expiry during a check still rejects the login", () => {
  let time = 0;
  const login = createLogin({ domain: "test.example", network: "test", now: () => time, check(message) {
    time += 300_000;
    return { message, network: "test", address: "example" };
  }});
  assert.throws(() => login.verify(login.challenge().text), { code: "expired" });
});
