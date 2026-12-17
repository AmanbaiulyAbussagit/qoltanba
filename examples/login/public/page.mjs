import { $, busy, run, translate } from "/common.mjs";
import { TEXTS } from "./texts.mjs";

let error = "";
const t = translate(TEXTS, () => showError(error));

function showError(code) {
  error = code;
  $("error").textContent = code ? t(`e-${code}` in TEXTS ? `e-${code}` : "e-other") : "";
}

async function call(path, body) {
  const response = await fetch(path, { method: "POST", body }).catch(() => null);
  const data = await response?.json().catch(() => null);
  if (!response?.ok || !data) throw new Error(data?.code ?? "other");
  return data;
}

function show(account) {
  $("in").hidden = !account.address;
  $("out").hidden = Boolean(account.address);
  $("replay").hidden = !$("signed").value;
  $("address").textContent = account.address ?? "";
  $("visits").textContent = account.visits ?? "";
}

async function challenge() {
  showError("");
  try {
    const { text } = await call("/api/challenge");
    $("text").textContent = text;
    URL.revokeObjectURL($("save").href);
    $("save").href = URL.createObjectURL(new Blob([text], { type: "text/plain" }));
    $("signed").value = "";
  } catch (e) {
    showError(e.message);
  }
}

/** The demo wallet stays for the life of the tab, so that a second visit finds the same account. */
async function demoWallet() {
  const wallet = await run("wallet", { phrase: sessionStorage.getItem("demo-wallet") ?? undefined, site: location.host });
  sessionStorage.setItem("demo-wallet", wallet.phrase);
  return wallet;
}

$("again").onclick = challenge;
$("demo").onclick = () =>
  busy($("demo"), t("signing"), async () => {
    showError("");
    const message = $("text").textContent;
    $("signed").value = await run("sign", { ...(await demoWallet()), message });
    $("login").scrollIntoView({ block: "center" });
    $("login").focus();
  }).catch(() => showError("other"));
$("login").onclick = () =>
  busy($("login"), t("logging"), async () => {
    showError("");
    show(await call("/api/login", $("signed").value));
  }).catch((e) => showError(e.message));
$("logout").onclick = async () => {
  await call("/api/logout");
  show({});
  await challenge();
};
// A thief who copied the signature would do exactly this.
$("replay").onclick = () => call("/api/login", $("signed").value).then(show, (e) => showError(e.message));

$("command").textContent = `qoltanba sign --phrase phrase.txt --site ${location.host} --message-file login.txt --out signed.txt`;
show(await (await fetch("/api/me")).json());
if ($("in").hidden) await challenge();
run("prepare").catch(() => {});
