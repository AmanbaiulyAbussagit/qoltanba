// node examples/login/server.mjs
// Serves the signature page at / and the sign-in example at /login/, on this computer only.
import { randomBytes } from "node:crypto";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { createLogin, LoginError } from "./login.mjs";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
const WEB = join(ROOT, "web");
const PAGES = join(ROOT, "examples/login/public");
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm",
};
// A signed text is about 6.5 KB.
const MAX_BODY = 16 * 1024;

/** The signature check: the same WebAssembly file the page uses. */
export async function loadCheck() {
  const library = await import(pathToFileURL(join(WEB, "pkg/qoltanba_wasm.js")).href);
  await library.default({ module_or_path: await readFile(join(WEB, "pkg/qoltanba_wasm_bg.wasm")) });
  const checker = new library.Checker();
  return (text) => checker.check(text);
}

async function body(request) {
  let text = "";
  for await (const part of request.setEncoding("utf8")) {
    text += part;
    if (text.length > MAX_BODY) throw new LoginError("size", "The text is too long.");
  }
  return text;
}

export function createApp({ domain, login }) {
  const origin = `http://${domain}`;
  /** session id -> address. A real site keeps these in its database and lets them expire. */
  const sessions = new Map();
  /** address -> number of visits: the whole "user table". */
  const visits = new Map();

  const sessionOf = (request) => /(?:^|;\s*)session=([\w-]{43})(?:;|$)/.exec(request.headers.cookie ?? "")?.[1];
  const account = (address) => (address ? { address, visits: visits.get(address) } : {});

  const api = {
    "GET /api/me": (request) => ({ data: account(sessions.get(sessionOf(request))) }),
    "POST /api/challenge": () => ({ data: login.challenge() }),
    "POST /api/login": async (request) => {
      const { address } = login.verify(await body(request));
      const id = randomBytes(32).toString("base64url");
      sessions.set(id, address);
      visits.set(address, (visits.get(address) ?? 0) + 1);
      // A site on the internet uses https and adds "; Secure".
      return { data: account(address), cookie: `session=${id}; HttpOnly; SameSite=Strict; Path=/` };
    },
    "POST /api/logout": (request) => {
      sessions.delete(sessionOf(request));
      return { data: {}, cookie: "session=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0" };
    },
  };

  return createServer(async (request, response) => {
    const answer = (status, type, content, headers = {}) =>
      response
        .writeHead(status, { "content-type": type, "x-content-type-options": "nosniff", "cache-control": "no-cache", ...headers })
        .end(content);
    const json = (status, data, headers) => answer(status, "application/json", JSON.stringify(data), headers);
    try {
      // Another host name means another site, as far as the signed text is concerned.
      if (request.headers.host !== domain) return answer(421, "text/plain", `Open ${origin}/ instead.\n`);
      const path = decodeURIComponent(new URL(request.url, origin).pathname);

      const action = api[`${request.method} ${path}`];
      if (action) {
        if (request.method === "POST" && request.headers.origin !== origin) return json(403, { code: "origin" });
        const { data, cookie } = await action(request);
        return json(200, data, cookie && { "set-cookie": cookie });
      }

      if (request.method !== "GET") return answer(405, "text/plain", "");
      const [folder, rest] = path.startsWith("/login/") ? [PAGES, path.slice("/login".length)] : [WEB, path];
      const file = join(folder, normalize(rest.endsWith("/") ? `${rest}index.html` : rest));
      if (!file.startsWith(folder + sep) || !TYPES[extname(file)]) return answer(404, "text/plain", "Not found\n");
      return answer(200, TYPES[extname(file)], await readFile(file));
    } catch (error) {
      if (error instanceof LoginError) return json(400, { code: error.code, message: error.message });
      if (error.code === "ENOENT" || error instanceof URIError) return answer(404, "text/plain", "Not found\n");
      console.error(error);
      return answer(500, "text/plain", "Server error\n");
    }
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const port = Number(process.env.PORT ?? 8787);
  const domain = `127.0.0.1:${port}`;
  const login = createLogin({ domain, network: "test", check: await loadCheck() });
  createApp({ domain, login }).listen(port, "127.0.0.1", () => {
    console.log(`Signature page:  http://${domain}/\nSign-in example: http://${domain}/login/`);
  });
}
