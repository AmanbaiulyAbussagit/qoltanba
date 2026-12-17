import { $, busy, copy, run, translate } from "./common.mjs";
import { EXAMPLE } from "./example.mjs";
import { REASONS, TEXTS } from "./texts.mjs";

/** The last answer, kept so that it can be shown again in another language. */
let answer = null;
let wallet = null;
let suggested = "";

const t = translate(TEXTS, () => {
  // The suggested message follows the language until the visitor types their own.
  if ($("message").value === suggested) $("message").value = suggested = TEXTS["message-default"][["en", "kk", "ru"].indexOf(document.documentElement.lang)];
  showAnswer();
});

function row(list, name, value, className = "") {
  const dt = document.createElement("dt");
  const dd = document.createElement("dd");
  dt.textContent = t(name);
  dd.textContent = value; // textContent: a signed message is a stranger's text and must never become markup
  dd.className = className;
  list.append(dt, dd);
}

function showAnswer() {
  const box = $("result");
  box.replaceChildren();
  if (!answer) return;
  if (answer.failed) {
    // Nothing was checked, so there is no stamp either: "not valid" would be a verdict.
    const text = document.createElement("p");
    text.className = "error";
    text.textContent = t("bad-library");
    box.append(text);
    return;
  }
  const card = document.createElement("div");
  card.className = `answer ${answer.ok ? "good" : "bad"}`;
  const stamp = document.createElement("strong");
  stamp.className = "stamp";
  stamp.textContent = t(answer.ok ? "valid" : "invalid");
  const text = document.createElement("p");
  text.textContent = t(answer.ok ? "valid-text" : answer.reason);
  card.append(stamp, text);
  if (answer.ok) {
    const list = document.createElement("dl");
    row(list, "message", answer.message);
    row(list, "address", answer.address, "code");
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
  answer = null;
  showAnswer();
  const text = $("signed").value;
  const result = await busy($("check"), t("checking"), () =>
    run("check", { text }).then(
      (checked) => ({ ok: true, ...checked }),
      (error) => (REASONS[error.message] ? { ok: false, reason: REASONS[error.message] } : { failed: true }),
    ),
  );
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

async function newWallet() {
  showSignError("");
  try {
    wallet = await run("wallet");
  } catch {
    showSignError("bad-library");
    return;
  }
  $("wallet-address").textContent = wallet.address;
  $("wallet").hidden = false;
  $("signed-box").hidden = true;
  $("new-wallet").hidden = true;
  run("prepare").catch(() => {}); // in the background, while the visitor types; `sign` reports a failure
}

async function sign() {
  showSignError("");
  $("signed-box").hidden = true;
  try {
    $("output").textContent = await busy($("sign"), t("signing"), () => run("sign", { ...wallet, message: $("message").value }));
    $("signed-box").hidden = false;
  } catch (error) {
    showSignError(REASONS[error.message] === "bad-format" ? "sign-failed" : "bad-library");
  }
}

$("check").onclick = check;
$("signed").oninput = () => setSigned($("signed").value);
$("example").onclick = () => { setSigned(EXAMPLE); check(); };
$("tamper").onclick = tamper;
$("new-wallet").onclick = newWallet;
$("another").onclick = newWallet;
$("sign").onclick = sign;
$("copy").onclick = () => copy($("copy"), $("output").textContent, t("copied"));
$("check-this").onclick = () => {
  setSigned($("output").textContent);
  $("signed").scrollIntoView({ block: "center" });
  check();
};
