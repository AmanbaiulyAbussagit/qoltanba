/* tslint:disable */
/* eslint-disable */

/**
 * What a valid signed message says.
 */
export class Checked {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    address: string;
    /**
     * Characters of the message that do not show or that reorder the text, as `U+202E`, separated by commas.
     * A page that shows the message must reveal them.
     */
    hidden: string;
    message: string;
    network: string;
    /**
     * Receivers inside the address that the signature does not prove, separated by commas.
     */
    unproven: string;
}

export class Checker {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Throws with the reason if the signed text is not valid.
     */
    check(signed_text: string): Checked;
    fingerprint(): string;
    constructor();
}

/**
 * Signing in the page is for the demo wallet only: a real recovery phrase must never be typed into a website.
 */
export class DemoSigner {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * A checker that reuses this signer's key: no second wait of seconds.
     */
    checker(): Checker;
    constructor();
    sign(phrase: string, address: string, message: string): string;
}

export function demo_address(phrase: string, index: number): string;

export function demo_phrase(): string;

/**
 * The demo wallet's own address for one site, so that two sites cannot tell they have the same visitor.
 */
export function demo_site_address(phrase: string, site: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_checked_free: (a: number, b: number) => void;
    readonly __wbg_checker_free: (a: number, b: number) => void;
    readonly __wbg_demosigner_free: (a: number, b: number) => void;
    readonly __wbg_get_checked_address: (a: number) => [number, number];
    readonly __wbg_get_checked_hidden: (a: number) => [number, number];
    readonly __wbg_get_checked_message: (a: number) => [number, number];
    readonly __wbg_get_checked_network: (a: number) => [number, number];
    readonly __wbg_get_checked_unproven: (a: number) => [number, number];
    readonly __wbg_set_checked_address: (a: number, b: number, c: number) => void;
    readonly __wbg_set_checked_hidden: (a: number, b: number, c: number) => void;
    readonly __wbg_set_checked_message: (a: number, b: number, c: number) => void;
    readonly __wbg_set_checked_network: (a: number, b: number, c: number) => void;
    readonly __wbg_set_checked_unproven: (a: number, b: number, c: number) => void;
    readonly checker_check: (a: number, b: number, c: number) => [number, number, number];
    readonly checker_fingerprint: (a: number) => [number, number];
    readonly checker_new: () => number;
    readonly demo_address: (a: number, b: number, c: number) => [number, number, number, number];
    readonly demo_phrase: () => [number, number];
    readonly demo_site_address: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly demosigner_checker: (a: number) => number;
    readonly demosigner_new: () => number;
    readonly demosigner_sign: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number, number];
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
