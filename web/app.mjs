import { $, announce, busy, copy, run, translate } from "./common.mjs";
import { EXAMPLE } from "./example.mjs";
import { REASONS, TEXTS } from "./texts.mjs";

/** The last answer, kept so that it can be shown again in another language. */
let answer = null;
let wallet = null;
let suggested = "";
let signedSeconds = 0;

const t = translate(TEXTS, () => {
  // The suggested message follows the language until the visitor types their own.
  if (!$("message").readOnly && $("message").value === suggested) $("message").value = suggested = TEXTS["message-default"][["en", "kk", "ru"].indexOf(document.documentElement.lang)];
  showAnswer();
  showWallet();
  showSignedIn();
});
// The static bundle can verify and sign offline, but does not include a login server.
if (location.hostname === "127.0.0.1" && ["/", "/index.html"].includes(location.pathname)) $("try-login").hidden = false;
const fill = (key, values) => Object.entries(values).reduce((text, [name, value]) => text.replaceAll(`{${name}}`, value), t(key));

function element(tag, className = "", text = "") {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.textContent = text; // textContent: everything shown here may be a stranger's text, never markup
  return node;
}

/**
 * A long address: its start and end, a button that copies all of it, and the whole of it on request. Both
 * ends are shown because an address with the same start and end is out of reach of a forger.
 */
function addressView(address) {
  const box = element("div", "address");
  const short = address.length > 32 ? `${address.slice(0, 16)}…${address.slice(-10)}` : address;
  const full = element("p", "code address-full", address);
  const details = element("details");
  details.append(element("summary", "", t("whole-address")), full);
  const button = element("button", "small", t("copy-address"));
  button.type = "button";
  button.dataset.t = "copy-address";
  button.onclick = () =>
    copy(button, address, t("address-copied"), () => {
      details.open = true;
      getSelection().selectAllChildren(full);
    }, t("copy-manually"));
  box.append(element("code", "address-short", short), button, details);
  return box;
}

/** The message, with every character the library calls hidden replaced by a visible mark. */
function messageView(message, hidden) {
  const dd = element("dd", "message");
  const marked = new Set(hidden.split(",").filter(Boolean).map((name) => parseInt(name.slice(2), 16)));
  let plain = "";
  for (const char of message) {
    if (!marked.has(char.codePointAt(0))) {
      plain += char;
      continue;
    }
    dd.append(plain, element("mark", "hidden-char", `U+${char.codePointAt(0).toString(16).toUpperCase().padStart(4, "0")}`));
    plain = "";
  }
  dd.append(plain);
  return dd;
}

function row(list, name, value) {
  const dd = value instanceof Element && value.tagName === "DD" ? value : element("dd");
  if (dd !== value) dd.append(value);
  list.append(element("dt", "", t(name)), dd);
}

function showAnswer() {
  const box = $("result");
  box.replaceChildren();
  if (!answer) return;
  if (answer.empty) {
    // Nothing was given, so there is no verdict either.
    box.append(element("p", "hint", t("hint-empty")));
    return;
  }
  if (answer.failed) {
    // Nothing was checked, so there is no stamp either: "not valid" would be a verdict.
    box.append(element("p", "error", t("bad-library")));
    return;
  }
  const card = element("div", `answer ${answer.ok ? "good" : "bad"}`);
  card.append(element("strong", "stamp", t(answer.ok ? "valid" : "invalid")), element("p", "", t(answer.ok ? "valid-text" : answer.reason)));
  if (answer.ok) {
    if (answer.hidden) card.append(element("p", "warning", fill("hidden-warning", { list: answer.hidden.replaceAll(",", ", ") })));
    const list = element("dl");
    row(list, "message", messageView(answer.message, answer.hidden));
    row(list, "address", addressView(answer.address));
    row(list, "network", t(answer.network));
    if (answer.unproven) row(list, "not-proven", `${t("not-proven-text")} ${answer.unproven.replaceAll(",", ", ")}`);
    card.append(list);
  }
  box.append(card);
}

/** Where the message is in a signed text: { lines, start, end }, or null without the two marker lines. */
function messageLines(text) {
  const lines = text.split("\n");
  const start = lines.indexOf("-----BEGIN ZCASH SIGNED MESSAGE-----") + 1;
  const end = lines.indexOf("-----BEGIN ZCASH ADDRESS SIGNATURE-----");
  return start > 0 && end > start ? { lines, start, end } : null;
}

function setSigned(text) {
  $("signed").value = text;
  answer = null;
  showAnswer();
  $("tamper").hidden = messageLines(text) === null;
}

async function check() {
  const text = $("signed").value;
  if (!text.trim()) {
    answer = { empty: true };
    showAnswer();
    return;
  }
  answer = null;
  showAnswer();
  $("result").setAttribute("aria-busy", "true");
  const result = await busy($("check"), t("checking"), () =>
    run("check", { text }).then(
      (checked) => ({ ok: true, ...checked }),
      (error) => (REASONS[error.message] ? { ok: false, reason: REASONS[error.message] } : { failed: true }),
    ),
  );
  $("result").removeAttribute("aria-busy");
  // The text may have been edited while the check ran: then this is the answer to something else.
  if ($("signed").value !== text) return;
  answer = result;
  showAnswer();
}

/** Changes one letter of the message, to show that the signature notices. */
function tamper() {
  const { lines, start, end } = messageLines($("signed").value);
  const at = lines.findIndex((line, i) => i >= start && i < end && /\p{L}/u.test(line));
  if (at < 0) lines[start] += "a"; // a message without letters gets one
  else lines[at] = lines[at].replace(/\p{L}(?=\P{L}*$)/u, (letter) => (letter === "a" ? "e" : "a"));
  setSigned(lines.join("\n"));
  check();
}

function showSignError(key) {
  $("sign-error").hidden = !key;
  if (!key) return;
  $("sign-error").dataset.t = key;
  $("sign-error").textContent = t(key);
}

function showWallet() {
  if (wallet) $("wallet-address").replaceChildren(addressView(wallet.address));
}

function showSignedIn() {
  $("signed-in").textContent = signedSeconds ? fill("signed-in", { s: signedSeconds }) : "";
}

async function newWallet() {
  showSignError("");
  try {
    wallet = await run("wallet");
  } catch {
    showSignError("bad-library");
    return;
  }
  showWallet();
  $("wallet").hidden = false;
  $("signed-box").hidden = true;
  $("output").textContent = "";
  $("new-wallet").hidden = true;
  run("prepare").catch(() => {}); // in the background, while the visitor types; `sign` reports a failure
}

async function sign() {
  showSignError("");
  $("signed-box").hidden = true;
  $("message").readOnly = true;
  $("another").disabled = true;
  const started = performance.now();
  const seconds = () => Math.floor((performance.now() - started) / 1000);
  const tick = () => ($("sign-elapsed").textContent = fill("elapsed", { s: seconds() }));
  tick();
  $("sign-progress").hidden = false;
  const timer = setInterval(tick, 1000);
  try {
    $("output").textContent = await busy($("sign"), t("signing"), () => run("sign", { ...wallet, message: $("message").value }));
    signedSeconds = Math.max(1, Math.round((performance.now() - started) / 1000));
    showSignedIn();
    $("signed-box").hidden = false;
    announce($("signed-in").textContent);
    run("prepare-check").catch(() => {}); // so that "Check it" answers at once
  } catch (error) {
    if (error.message === "login-only") return showSignError("login-only");
    const reason = REASONS[error.message];
    showSignError(reason === "bad-format" ? "sign-failed" : reason === "bad-phrase-message" ? reason : "bad-library");
  } finally {
    clearInterval(timer);
    $("sign-progress").hidden = true;
    $("message").readOnly = false;
    $("another").disabled = false;
  }
}

$("message").oninput = () => { $("signed-box").hidden = true; showSignError(""); };
$("check").onclick = check;
$("signed").oninput = () => setSigned($("signed").value);
// The first check builds a key for about two seconds: start it once the visitor shows interest.
$("signed").addEventListener("focus", () => run("prepare-check").catch(() => {}), { once: true });
$("example").onclick = () => {
  setSigned(EXAMPLE);
  check();
};
$("tamper").onclick = tamper;
$("new-wallet").onclick = newWallet;
$("another").onclick = newWallet;
$("sign").onclick = sign;
$("copy").onclick = () =>
  copy($("copy"), $("output").textContent, t("copied"), () => getSelection().selectAllChildren($("output")), t("copy-manually"));
$("check-this").onclick = () => {
  setSigned($("output").textContent);
  $("signed").scrollIntoView({ block: "center" });
  check();
};
