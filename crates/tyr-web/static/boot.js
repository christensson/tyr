// Before the first paint: the theme chosen last time. At the end the app, which takes the place
// of the page's loader (#boot) once the server has answered. (A file, not an inline
// script: the page's Content-Security-Policy runs no inline script.)
document.documentElement.dataset.theme = localStorage.getItem("tyr-theme") || "auto";
// Chrome sends a plain "keydown" event, without a key, when an entry of a <datalist> is
// taken. The app's key handlers would fail on it and answer no key afterwards, so it is
// stopped before any of them, also those of views opened later.
addEventListener("keydown", (e) => {
  if (!(e instanceof KeyboardEvent)) e.stopImmediatePropagation();
}, true);
import("/tyr-web.js")
  .then((m) => m.default("/tyr-web_bg.wasm"))
  .catch((e) => {
    // Not spinning for ever: say why.
    const boot = document.getElementById("boot");
    if (boot) {
      boot.classList.add("failed");
      boot.textContent = "tyr could not start: " + e + ". Reload the page, or run `tyr webui` again.";
    }
  });
