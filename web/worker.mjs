// Proving takes seconds, so it runs here and the page stays responsive. Nothing in this file uses the network
// except loading the library itself from the same folder.
import init, { Checker, DemoSigner, demo_address, demo_phrase, demo_site_address } from "./pkg/qoltanba_wasm.js";

const ready = init();
let checker;
let signer;

const actions = {
  /** A new demo wallet. Its phrase lives in the page only. */
  wallet: ({ phrase = demo_phrase(), site }) => ({
    phrase,
    address: site ? demo_site_address(phrase, site) : demo_address(phrase, 0),
  }),
  prepare: () => {
    signer ??= new DemoSigner();
  },
  sign: ({ phrase, address, message }) => {
    signer ??= new DemoSigner();
    return signer.sign(phrase, address, message);
  },
  check: ({ text }) => {
    checker ??= new Checker();
    const { address, network, message, unproven } = checker.check(text);
    return { address, network, message, unproven };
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
