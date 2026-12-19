// The throwaway wallet exists only inside this worker. Do not send its words to the page.
import init, { Checker, DemoSigner, demo_address, demo_phrase, demo_site_address } from "./pkg/qoltanba_wasm.js";

let ready, checker, signer, wallet;
const getSigner = () => (signer ??= new DemoSigner());
const getChecker = () => (checker ??= signer ? signer.checker() : new Checker());

function createWallet(site) {
  const phrase = demo_phrase();
  const address = site ? demo_site_address(phrase, site) : demo_address(phrase, 0);
  wallet = { phrase, address, site };
  return { address };
}

const actions = {
  wallet: () => createWallet(),
  prepare: () => { getSigner(); },
  "prepare-check": () => { getChecker(); },
  sign: ({ address, message }) => {
    if (!wallet || wallet.site || address !== wallet.address) throw new Error("wallet");
    if (message.split(/\r?\n/, 1)[0].endsWith(" wants you to sign in with your Zcash address.")) throw new Error("login-only");
    return getSigner().sign(wallet.phrase, address, message);
  },
  login: ({ message }) => {
    const host = self.location.host;
    const lines = message.split("\n");
    if (lines[0] !== `${host} wants you to sign in with your Zcash address.` ||
        lines[4] !== `Domain: ${host}` || lines[5] !== "Network: test") throw new Error("domain");
    if (wallet?.site !== host) createWallet(host);
    return getSigner().sign(wallet.phrase, wallet.address, message);
  },
  check: ({ text }) => {
    const checked = getChecker().check(text);
    try {
      const { address, network, message, unproven, hidden } = checked;
      return { address, network, message, unproven, hidden };
    } finally {
      checked.free();
    }
  },
};

onmessage = async ({ data: { id, action, input } }) => {
  try {
    await (ready ??= init().catch((err) => { ready = undefined; throw err; }));
    postMessage({ id, result: actions[action](input) });
  } catch (error) {
    postMessage({ id, error: error?.message ?? String(error) });
  }
};
