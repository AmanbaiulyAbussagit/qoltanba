# What the verifier sees

Qoltanba is an experimental, offline signature prototype. A signature is **not encryption**. Treat signed text and addresses as public. No component needs a funded wallet, viewing key export, node RPC or block explorer.

| Component | Data available to it | Retention in this example |
|---|---|---|
| Signer | Throwaway wallet, message, selected address | Browser worker memory; the page receives the address or signed text, never recovery words. Reload or terminate the worker to discard its state. This does not promise physical memory erasure. |
| Browser page | Address, signed text, verification result | Current document. Only the language preference is written to local storage. The login page deletes a legacy demo key from session storage. The CLI instead uses user-controlled local files. |
| Anyone with the signed text | Message, address, visible receivers, network, proof and signature | A recipient can keep and redistribute them indefinitely. Verification proves only the Orchard receiver, not a person's identity, other receivers or funds. |
| Local challenge server | Domain, nonce, times, a random secret per text, submitted signed text and the HTTP connection | Challenge map: at most 10,000 entries; five minutes of validity. No eviction of unexpired entries at capacity. Submitted signatures are checked, not added to the session table. |
| Pre-login cookie | The random secret that binds the latest text to this browser | `pending`, `HttpOnly`, `SameSite=Strict`, `Path=/api`, `Max-Age` up to the text's expiry (300 seconds); replaced by the next text, cleared on successful sign-in. |
| Session | Random cookie identifier, account address and expiry | Up to 1,000 sessions, 15 minutes absolute lifetime; rotated on successful login, revoked on sign-out. `HttpOnly`, `SameSite=Strict`, `Path=/`, `Max-Age=900`. |
| Visit counter | Address, count, time of expiry | At most 1,000 entries, expires one hour after last successful sign-in or earlier under capacity pressure. Signing out is not a request to erase the counter. |

Expired records stop being accepted at the time limit. A periodic sweep removes stale entries in memory every minute, subject to event-loop scheduling. Restarting the server drops all entries. Recovery words or signed text must not go into telemetry. This server does not deliberately record client IP addresses, but the transport and OS have access to connection metadata.

## Trust decisions

- Use a trusted local copy. A modified client could show a different message, request a signature or disclose data. A worker is not a security boundary against malicious page code or browser extensions.
- The generic browser signer declines recognized login messages. The dedicated login worker checks the intended host and test network. Read the actual challenge before approving it. Only the server checks whether a challenge is live, unused and issued to this browser. Each text is bound to the browser that requested it by the `pending` cookie: someone who sees the text, and signs it with an address of their own, cannot sign in with it or use it up, because their request does not carry that cookie. Invalid signatures do not consume a challenge either. Only the latest text a browser received can sign it in, so an older text in another tab is refused as unknown. The binding is only as strong as the cookie: malware or a browser extension that can read this browser's cookies, or another local service on `127.0.0.1` (cookies do not separate ports), can get it.
- The server verifies the exact signed challenge, not whether the chosen address was derived specifically for the site. Reusing the same address is observable. Even with a different address, IP, timing, cookies, the message and other accounts can correlate activity.
- Logout and wallet removal are different: log out first to revoke the session, then forget the temporary wallet. Reloading can lose access to the throwaway account. No real recovery phrase belongs on either web page.

## Deployment boundary

This is a loopback example, **not a public identity provider**. It checks Host and POST Origin, bounds request bodies at 16 KiB, rejects malformed UTF-8, and admits up to 120 combined challenge/login requests per rolling minute across the instance, far more than one person makes by hand. A login request is charged only after its cheap checks pass (this site's `Domain:` line and a known, unused, unexpired nonce), so junk posts are refused without using up the budget. Logout and session reads are not charged. API responses are not cached. Local HTTP cookies do not have `Secure`; do not reverse-proxy this example as-is.

A real deployment needs independent protocol and implementation review, an authenticated wallet integration, HTTPS and secure cookies, per-client limits, isolated verification workers, consistent clocks, atomic challenge consumption across replicas, explicit retention policies and a tested account recovery/migration design. Do not put real funds or sensitive accounts behind the demo.
