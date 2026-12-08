// Before the first paint: the theme chosen last time. Then the app, which takes the place
// of the page's loader (#boot) once the server has answered. (A file, not an inline
// script: the page's Content-Security-Policy runs no inline script.)
document.documentElement.dataset.theme = localStorage.getItem("tyr-theme") || "auto";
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
