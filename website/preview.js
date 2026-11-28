const themeSwitch = document.querySelector(".theme-switch");
const shot = document.querySelector("#product-shot");
const themes = [...themeSwitch.querySelectorAll("button")];

themeSwitch.hidden = false;
let selection = 0;

themes.forEach((theme) => {
  theme.addEventListener("click", async () => {
    const request = ++selection;
    const next = new Image();
    next.src = theme.dataset.image;
    try {
      await next.decode();
    } catch {
      return;
    }
    if (request !== selection) return;

    shot.src = next.src;
    themes.forEach((button) => button.setAttribute("aria-pressed", String(button === theme)));
  });
});
