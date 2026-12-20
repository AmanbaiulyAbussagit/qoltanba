import { $, forgetWallet, run, translate } from "/common.mjs";
import { TEXTS } from "./texts.mjs";

let error = "", notice = "", pending = "", retry, expires = 0, hasWallet = false;
let t;
t = translate(TEXTS, () => { if (t) render(); });
// Remove data from older releases without ever reading it.
try { sessionStorage.removeItem("demo-wallet"); } catch { /* storage may be disabled */ }

function updateTime() {
  const left = Math.max(0, Math.ceil((expires - Date.now()) / 1000));
  const time = `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
  // No text has been issued (still loading, or the request failed): nothing can have expired yet.
  $("countdown").textContent = !expires ? "" : left ? t("remaining").replace("{time}", time) : t("e-expired");
  $("demo").disabled = !!pending || !left;
  $("login").disabled = !!pending || !left || !$("signed").value.trim();
}

function render() {
  $("loading").hidden = pending !== "loading";
  $("feedback").hidden = !error;
  $("error").textContent = error ? t(`e-${error}` in TEXTS ? `e-${error}` : "e-other") : "";
  $("notice").textContent = notice ? t(notice) : "";
  $("retry").hidden = !retry;
  $("forget").hidden = !hasWallet || !$("in").hidden;
  for (const button of document.querySelectorAll("main button")) {
    button.disabled = !!pending;
    button.textContent = t(button.dataset.t);
  }
  if (pending === "signing") $("demo").textContent = t(pending);
  if (pending === "logging") $("login").textContent = t(pending);
  $("signed").readOnly = !!pending;
  updateTime();
}

async function request(action, body) {
  const response = await fetch(`/api/${action}`, {
    method: action === "me" ? "GET" : "POST", body, cache: "no-store", signal: AbortSignal.timeout(15000),
  }).catch(() => null);
  const data = await response?.json().catch(() => null);
  if (!response?.ok || !data || typeof data !== "object" || Array.isArray(data)) throw new Error(data?.code || "other");
  if (action === "login" || (action === "me" && Object.keys(data).length)) {
    if (!data.address || typeof data.address !== "string" || !Number.isSafeInteger(data.visits) || !Number.isFinite(data.expires)) throw new Error("other");
  }
  return data;
}

async function perform(label, task, recovery) {
  if (pending) return;
  pending = label;
  error = notice = "";
  retry = undefined;
  render();
  try { await task(); }
  catch (e) {
    error = label === "logout" ? "logout" : e.message || "other";
    retry = recovery;
  } finally {
    pending = "";
    render();
    if (error) $("feedback").scrollIntoView({ block: "center" });
  }
}

let expiration;
function show(account) {
  clearTimeout(expiration);
  $("in").hidden = !account.address;
  $("out").hidden = Boolean(account.address);
  $("address").textContent = account.address ?? "";
  $("visits").textContent = account.visits ?? "";
  $("replay").hidden = !$("signed").value;
  if (account.address) {
    expiration = setTimeout(refresh, Math.max(1000, account.expires - Date.now() + 100));
    $("in").scrollIntoView({ block: "center" });
  }
}

async function challenge() {
  expires = 0;
  $("signed").value = $("text").textContent = "";
  if ($("save").href) URL.revokeObjectURL($("save").href);
  $("save").removeAttribute("href");
  const data = await request("challenge");
  if (!data.text || typeof data.text !== "string" || !Number.isFinite(data.expires)) throw new Error("other");
  expires = data.expires;
  $("text").textContent = data.text;
  $("save").href = URL.createObjectURL(new Blob([data.text], { type: "text/plain" }));
}

function refresh() {
  if (pending) { expiration = setTimeout(refresh, 1000); return; }
  $("out").hidden = $("in").hidden = true;
  return perform("loading", async () => {
    const account = await request("me");
    show(account);
    if (!account.address) await challenge();
  }, refresh);
}

$("retry").onclick = () => retry?.();
$("again").onclick = () => perform("loading", challenge, refresh);
$("signed").oninput = updateTime;
$("demo").onclick = () => perform("signing", async () => {
  hasWallet = true;
  try { $("signed").value = await run("login", { message: $("text").textContent }); }
  catch (e) { throw new Error(e.message === "domain" ? "domain" : "wallet"); }
  $("login").scrollIntoView({ block: "center" });
});
$("login").onclick = () => perform("logging", async () => show(await request("login", $("signed").value)), refresh);
$("replay").onclick = () => perform("replay", async () => show(await request("login", $("signed").value)));
async function logout() {
  let signedOut = false;
  await perform("logout", async () => {
    await request("logout");
    show({});
    window.scrollTo(0, 0);
    signedOut = true;
  }, logout);
  if (signedOut) await perform("loading", challenge, refresh);
}
$("logout").onclick = logout;
$("forget").onclick = () => {
  forgetWallet();
  hasWallet = false;
  $("signed").value = "";
  notice = "forgotten";
  render();
};
$("command").textContent = `qoltanba sign --phrase phrase.txt --site ${location.host} --message-file login.txt --out signed-login.txt`;
setInterval(updateTime, 1000);
window.addEventListener("pageshow", (event) => { if (event.persisted) refresh(); });
await refresh();
