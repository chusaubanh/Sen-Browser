function desktopPlatform({ userAgentData, platform = "", userAgent = "", maxTouchPoints = 0 }) {
  if (userAgentData?.mobile || /Android|iPad|iPhone|iPod|Windows Phone/i.test(userAgent)) {
    return null;
  }

  const hint = userAgentData?.platform?.toLowerCase();
  if (hint === "windows") return "windows";
  if (hint === "macos") return maxTouchPoints > 1 ? null : "macos";
  if (hint && hint !== "unknown") return null;

  if (/^Win/i.test(platform) || /Windows NT/i.test(userAgent)) return "windows";
  if (/^Mac/i.test(platform) || /Macintosh/i.test(userAgent)) {
    return maxTouchPoints > 1 ? null : "macos";
  }
  return null;
}

const platform = desktopPlatform(navigator);
const recommendation = platform && document.querySelector(`[data-download-platform="${platform}"]`);
if (recommendation) {
  const primary = document.querySelector("[data-download-primary]");
  primary.href = recommendation.href;
  primary.textContent = recommendation.textContent.trim();
  document.querySelector("[data-download-options]").hidden = false;
}
