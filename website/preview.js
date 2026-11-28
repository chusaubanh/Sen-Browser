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

const workspaces = document.documentElement.lang === "vi"
  ? {
      work: ["Tài khoản công việc", "Tài liệu dự án", "Lịch nhóm"],
      personal: ["Tài khoản cá nhân", "Trang để đọc sau", "Kế hoạch cuối tuần"],
    }
  : {
      work: ["Work account", "Project brief", "Team calendar"],
      personal: ["Personal account", "Reading list", "Weekend plans"],
    };
const demoControls = document.querySelector(".demo-controls");
const demoButtons = [...demoControls.querySelectorAll("button")];
const demoItems = ["account", "first", "second"].map((id) => document.querySelector(`#demo-${id}`));

demoControls.hidden = false;

demoButtons.forEach((button) => {
  button.addEventListener("click", () => {
    demoButtons.forEach((item) => item.setAttribute("aria-pressed", String(item === button)));
    const labels = workspaces[button.dataset.workspace];
    demoItems.forEach((item, index) => {
      item.textContent = labels[index];
    });
  });
});
