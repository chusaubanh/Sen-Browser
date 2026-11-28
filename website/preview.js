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

const rail = document.querySelector("#feature-rail");
const railControls = document.querySelector(".rail-controls");
const railButtons = [...railControls.querySelectorAll("button")];
const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

railControls.hidden = false;

function updateRailControls() {
  const remaining = rail.scrollWidth - rail.clientWidth - rail.scrollLeft;
  railButtons[0].disabled = rail.scrollLeft < 2;
  railButtons[1].disabled = remaining < 2;
}

railButtons.forEach((button) => {
  button.addEventListener("click", () => {
    const itemWidth = rail.firstElementChild.getBoundingClientRect().width;
    const gap = Number.parseFloat(getComputedStyle(rail).columnGap);
    rail.scrollBy({
      left: Number(button.dataset.step) * (itemWidth + gap),
      behavior: reducedMotion.matches ? "instant" : "smooth",
    });
  });
});

rail.addEventListener("scroll", updateRailControls, { passive: true });
new ResizeObserver(updateRailControls).observe(rail);
updateRailControls();

const memoryStates = document.documentElement.lang === "vi"
  ? {
      before: ["Ba trang đang tải trong bộ nhớ", "Trang đọc sau · Đã tải", "Trang tham khảo · Đã tải"],
      after: ["Một trang còn tải trong bộ nhớ", "Trang đọc sau · Đang ngủ", "Trang tham khảo · Đang ngủ"],
    }
  : {
      before: ["Three pages loaded", "Reading list · Loaded", "Reference page · Loaded"],
      after: ["One page still loaded", "Reading list · Asleep", "Reference page · Asleep"],
    };
const demoControls = document.querySelector(".demo-controls");
const demoButtons = [...demoControls.querySelectorAll("button")];
const demoContent = document.querySelector(".demo-content");
const demoItems = ["status", "second", "third"].map((id) => document.querySelector(`#demo-${id}`));

demoControls.hidden = false;

demoButtons.forEach((button) => {
  button.addEventListener("click", () => {
    demoButtons.forEach((item) => item.setAttribute("aria-pressed", String(item === button)));
    const mode = button.dataset.memory;
    const labels = memoryStates[mode];
    demoContent.dataset.mode = mode;
    demoItems.forEach((item, index) => {
      item.textContent = labels[index];
    });
  });
});
