// Before the first paint: the theme chosen last time. Then the app. (A file, not an
// inline script: the page's Content-Security-Policy runs no inline script.)
document.documentElement.dataset.theme = localStorage.getItem("tyr-theme") || "auto";
import("/tyr-web.js").then((m) => m.default("/tyr-web_bg.wasm"));
