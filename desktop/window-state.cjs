const { readFileSync, writeFileSync, renameSync } = require('node:fs');
const { join } = require('node:path');

function validState(value) {
  return value?.v === 1 && ['width', 'height'].every(key =>
    Number.isSafeInteger(value[key]) && value[key] >= 100 && value[key] <= 32768)
    && typeof value.maximized === 'boolean' && Number.isSafeInteger(value.displayId);
}

function windowOptions(display, saved) {
  const { workArea, bounds } = display;
  // 保持屏幕宽高比，面积约为屏幕一半；工作区限制避免遮挡任务栏。
  const scale = Math.min(Math.SQRT1_2, workArea.width / bounds.width, workArea.height / bounds.height);
  const width = Math.min(workArea.width, Math.max(Math.min(400, workArea.width),
    saved?.width ?? Math.round(bounds.width * scale)));
  const height = Math.min(workArea.height, Math.max(Math.min(400, workArea.height),
    saved?.height ?? Math.round(bounds.height * scale)));
  return { width, height, minWidth: Math.min(400, workArea.width), minHeight: Math.min(400, workArea.height),
    x: workArea.x + Math.round((workArea.width - width) / 2),
    y: workArea.y + Math.round((workArea.height - height) / 2) };
}

function prepareWindowState({ screen, profile, wayland = false, warn = console.warn }) {
  const path = join(profile.path, 'window-state.json');
  let saved = null;
  try {
    profile.verify();
    const data = readFileSync(path, 'utf8');
    if (data.length <= 1024) {
      const value = JSON.parse(data);
      if (validState(value)) saved = value;
    }
  } catch (error) {
    if (error.code !== 'ENOENT') warn('窗口尺寸记录不可用，将使用默认尺寸');
  }
  // Wayland不支持全局鼠标坐标，使用主屏；已有记录优先匹配原显示屏。
  const display = screen.getAllDisplays().find(item => item.id === saved?.displayId)
    ?? (wayland ? screen.getPrimaryDisplay() : screen.getDisplayNearestPoint(screen.getCursorScreenPoint()));
  return {
    options: windowOptions(display, saved),
    attach(window) {
      let timer;
      const save = () => {
        clearTimeout(timer);
        if (window.isDestroyed() || window.isMinimized() || window.isFullScreen()) return;
        const bounds = window.getNormalBounds();
        const value = { v: 1, width: bounds.width, height: bounds.height,
          maximized: window.isMaximized(), displayId: screen.getDisplayMatching(bounds).id };
        if (!validState(value)) return;
        try {
          profile.verify();
          writeFileSync(`${path}.tmp`, JSON.stringify(value) + '\n', { mode: 0o600 });
          renameSync(`${path}.tmp`, path);
        } catch { warn('无法保存窗口尺寸，下次启动可能使用原尺寸'); }
      };
      for (const event of ['resize', 'move', 'maximize', 'unmaximize']) window.on(event, () => {
        clearTimeout(timer);
        timer = setTimeout(save, 250);
        timer.unref();
      });
      window.on('close', save);
      window.on('closed', () => clearTimeout(timer));
      if (saved?.maximized) window.maximize();
    },
  };
}

module.exports = { prepareWindowState, windowOptions };
