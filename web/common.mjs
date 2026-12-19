// Shared by the main page and the sign-in example: the worker, the languages and a few page helpers.

let worker;
const waiting = new Map();
let last = 0;

// Terminate rather than just dropping a JS string reference to a demo secret.
export function forgetWallet() {
  worker?.terminate();
  worker = undefined;
  for (const { reject } of waiting.values()) reject(new Error("library"));
  waiting.clear();
}

function startWorker() {
  const current = new Worker(new URL("./worker.mjs", import.meta.url), { type: "module" });
  current.onmessage = ({ data }) => {
    const promise = waiting.get(data.id);
    if (!promise) return;
    waiting.delete(data.id);
    if ("error" in data) promise.reject(new Error(data.error));
    else promise.resolve(data.result);
  };
  current.onerror = current.onmessageerror = () => { if (worker === current) forgetWallet(); };
  return current;
}

export const run = (action, input = {}) => new Promise((resolve, reject) => {
  worker ??= startWorker();
  const id = ++last;
  waiting.set(id, { resolve, reject });
  worker.postMessage({ id, action, input });
});

export const $ = (id) => document.getElementById(id);

/** The words for a key in the current language. Set by `translate`. */
let words = () => "";

const LANGUAGES = ["en", "kk", "ru"];
const known = (name) => LANGUAGES.find((l) => l === name?.toLowerCase().split("-")[0]);
// The visitor's choice, or the first of the browser's languages that the page speaks.
let saved;
try { saved = localStorage.getItem("language"); } catch { /* storage is optional */ }
let language = known(saved) ?? navigator.languages.map(known).find(Boolean) ?? "en";

/** Fills every element marked data-t, and again when a language button is pressed. Returns the lookup. */
export function translate(texts, changed = () => {}) {
  const t = (key) => texts[key][LANGUAGES.indexOf(language)];
  words = t;
  const show = () => {
    document.documentElement.lang = language;
    document.title = t("page-title");
    // A button that is working says so; `busy` gives it its words back.
    for (const element of document.querySelectorAll("[data-t]:not(:disabled)")) element.textContent = t(element.dataset.t);
    for (const button of document.querySelectorAll("[data-language]"))
      button.setAttribute("aria-pressed", String(button.dataset.language === language));
    changed();
  };
  for (const button of document.querySelectorAll("[data-language]"))
    button.onclick = () => {
      language = button.dataset.language;
      try { localStorage.setItem("language", language); } catch { /* keep the choice in memory */ }
      show();
    };
  show();
  return t;
}

/** Says something to screen readers without moving the focus. Needs an element with id "announce" and role "status". */
export function announce(text) {
  const box = $("announce");
  if (!box) return;
  box.textContent = "";
  // A new text node after a pause, so that the same words are read again.
  setTimeout(() => (box.textContent = text), 50);
}

/**
 * Copies text and says so on the button for a moment. Without clipboard access (a page opened over plain
 * http from another computer, or a refused permission) `fallback` selects the text for the visitor to copy, and
 * the button tells how.
 */
export async function copy(button, text, done, fallback = () => {}, manually = done) {
  let said = done;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    fallback();
    said = manually;
  }
  button.textContent = said;
  announce(said);
  setTimeout(() => (button.textContent = words(button.dataset.t)), 2000);
}

/** Marks a button as working while `task` runs. */
export async function busy(button, label, task) {
  button.disabled = true;
  button.textContent = label;
  try {
    return await task();
  } finally {
    button.disabled = false;
    button.textContent = words(button.dataset.t);
  }
}
