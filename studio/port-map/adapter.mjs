// The studio renders through Port Map's own adapter — the same one the app uses —
// so a screen edited here IS the screen the app draws. Nothing app-specific is
// duplicated: this file only re-exports the app's adapter.
export { adapter } from "../../ui/adapter.js";
