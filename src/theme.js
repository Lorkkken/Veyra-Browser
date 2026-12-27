let themeTimer;
function applyTheme(name) {
  const page = document.documentElement;
  if (page.dataset.theme === name || !['light','dark','veyra'].includes(name)) return;
  page.classList.add('changing-theme');
  page.dataset.theme = name;
  clearTimeout(themeTimer);
  themeTimer = setTimeout(() => page.classList.remove('changing-theme'),
    parseFloat(getComputedStyle(page).getPropertyValue('--long')));
}
