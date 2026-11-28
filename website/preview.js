const workspaces = [
  {
    first: "Tài liệu dự án",
    second: "Lịch tuần",
    title: "Góc làm việc",
    note: "Tài liệu, lịch và những gì bạn đang làm dở.",
  },
  {
    first: "Trang muốn đọc",
    second: "Kế hoạch cuối tuần",
    title: "Góc cá nhân",
    note: "Những trang bạn để dành cho mình.",
  },
];

const buttons = Array.from(document.querySelectorAll(".spaces button"));
const fields = Object.fromEntries(
  Object.keys(workspaces[0]).map((key) => [key, document.getElementById(`demo-${key}`)]),
);

buttons.forEach((button, index) => {
  button.addEventListener("click", () => {
    buttons.forEach((item) => item.setAttribute("aria-pressed", String(item === button)));
    for (const [key, text] of Object.entries(workspaces[index])) {
      fields[key].textContent = text;
    }
  });
});
