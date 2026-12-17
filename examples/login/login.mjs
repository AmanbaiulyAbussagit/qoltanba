// "Sign in with Zcash" for a server: issue a text, check the signed text, name the account.
// No dependencies and no framework. Copy this file into your project and give it a `check` function.
import { randomBytes } from "node:crypto";

export class LoginError extends Error {
  constructor(code, message) {
    super(message);
    this.code = code;
  }
}

const MAX_WAITING = 10_000;
const line = (text, name) => new RegExp(`^${name}: (.+)$`, "m").exec(text)?.[1];

/**
 * domain   what the visitor sees in the address bar, e.g. "forum.example"
 * network  "main" or "test"; addresses of other networks are refused
 * check    (signedText) => { address, network, message }, throws if the signature is not valid
 * minutes  how long a text can be used
 */
export function createLogin({ domain, network, check, minutes = 5, now = Date.now }) {
  /** nonce -> { text, expires, used } */
  const issued = new Map();

  const forgetOld = () => {
    for (const [nonce, { expires }] of issued) if (expires <= now() - minutes * 60_000) issued.delete(nonce);
    // Somebody may ask for texts without end: the oldest ones go first.
    while (issued.size >= MAX_WAITING) issued.delete(issued.keys().next().value);
  };

  return {
    /** A new text to sign. It works once, for this site, for a few minutes. */
    challenge() {
      forgetOld();
      const nonce = randomBytes(16).toString("base64url");
      const start = now();
      const expires = start + minutes * 60_000;
      const text = [
        `${domain} wants you to sign in with your Zcash address.`,
        "",
        `Signing costs nothing and moves no money. Sign only if you opened ${domain} yourself.`,
        "",
        `Domain: ${domain}`,
        `Network: ${network}`,
        `Nonce: ${nonce}`,
        `Issued At: ${new Date(start).toISOString()}`,
        `Expires At: ${new Date(expires).toISOString()}`,
      ].join("\n");
      issued.set(nonce, { text, expires, used: false });
      return { text, expires };
    },

    /** The address that signed in. Throws a LoginError with a `code` for everything else. */
    verify(signedText) {
      const raw = String(signedText).replaceAll("\r\n", "\n");
      // Cheap questions first, so that nonsense does not cost the server a proof check. Nothing here is
      // trusted yet: the comparison with the issued text below is what counts.
      if (line(raw, "Domain") !== domain) throw new LoginError("domain", "This text was made for another site.");
      const entry = issued.get(line(raw, "Nonce"));
      if (!entry) throw new LoginError("unknown", "This site did not issue the text, or it is too old.");
      if (entry.used) throw new LoginError("used", "This text has been used already.");
      if (now() >= entry.expires) throw new LoginError("expired", "The text has expired.");

      let signed;
      try {
        signed = check(raw);
      } catch {
        throw new LoginError("signature", "The signature is not valid.");
      }
      if (signed.network !== network) throw new LoginError("network", "The address belongs to another network.");
      if (signed.message !== entry.text) throw new LoginError("changed", "This is not the text the site issued.");
      entry.used = true;
      return { address: signed.address };
    },
  };
}
