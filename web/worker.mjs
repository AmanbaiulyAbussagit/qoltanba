// Proving takes seconds, so it runs here and the page stays responsive. Nothing in this file uses the network
// except loading the library itself from the same folder.
import init, { Checker, DemoSigner, demo_address, demo_phrase, demo_site_address } from "./pkg/qoltanba_wasm.js";

const ready = init();
let checker;
let signer;

// Building a key takes seconds. A checker made from the signer reuses its key instead.
const getSigner = () => (signer ??= new DemoSigner());
const getChecker = () => (checker ??= signer ? signer.checker() : new Checker());

const actions = {
  /** A new demo wallet. Its phrase lives in the page only. */
  wallet: ({ phrase = demo_phrase(), site }) => ({
    phrase,
    address: site ? demo_site_address(phrase, site) : demo_address(phrase, 0),
  }),
  prepare: () => {
    getSigner();
  },
  "prepare-check": () => {
    getChecker();
  },
  sign: ({ phrase, address, message }) => getSigner().sign(phrase, address, message),
  check: ({ text }) => {
    const { address, network, message, unproven, hidden } = getChecker().check(text);
    return { address, network, message, unproven, hidden };
  },
};

onmessage = async ({ data: { id, action, input } }) => {
  try {
    await ready;
    postMessage({ id, result: actions[action](input) });
  } catch (error) {
    postMessage({ id, error: error?.message ?? String(error) });
  }
};
