const { openSync, fstatSync, fsyncSync, readSync, closeSync, writeFileSync, renameSync, unlinkSync } = require('node:fs');
const { randomUUID } = require('node:crypto');
const { join } = require('node:path');
const { openReadOnlyFlags, assertNotSymlinkSync } = require('./platform.cjs');

const MAX_STATE_BYTES = 4096;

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
  function readState() {
    profile.verify();
    let fd;
    try {
      assertNotSymlinkSync(path, 'file');
      fd = openSync(path, openReadOnlyFlags({ nonblock: true }));
      const stat = fstatSync(fd);
      if (!stat.isFile()) throw new Error('invalid_window_state_file');
      if (stat.size > MAX_STATE_BYTES) return { value: null, writable: false };
      const buffer = Buffer.alloc(MAX_STATE_BYTES + 1);
      const length = readSync(fd, buffer, 0, buffer.length, 0);
      if (length !== stat.size) return { value: null, writable: false };
      let value;
      try { value = JSON.parse(buffer.subarray(0, length).toString('utf8')); }
      catch { return { value: null, writable: true }; }
      // 新格式使用默认窗口尺寸，保留原文件供相应版本使用。
      if (value && Object.hasOwn(value, 'v') && value.v !== 1) return { value: null, writable: false };
      return { value: value?.v === 1 ? value : null, writable: true };
    } catch (error) {
      if (error.code === 'ENOENT') return { value: null, writable: true };
      throw error;
    } finally {
      if (fd !== undefined) closeSync(fd);
    }
  }
  let saved = null;
  try {
    const { value } = readState();
    if (validState(value)) saved = value;
  } catch { warn('窗口尺寸记录不可用，将使用默认尺寸'); }
  // Wayland不支持全局鼠标坐标，使用主屏；已有记录优先匹配原显示屏。
  const display = screen.getAllDisplays().find(item => item.id === saved?.displayId)
    ?? (wayland ? screen.getPrimaryDisplay() : screen.getDisplayNearestPoint(screen.getCursorScreenPoint()));
  return {
    options: windowOptions(display, saved),
    attach(window) {
      let timer, lastSaved = null;
      const save = () => {
        clearTimeout(timer);
        if (window.isDestroyed() || window.isMinimized() || window.isFullScreen()) return;
        const temporary = `${path}.${randomUUID()}.tmp`;
        let created = false;
        try {
          const bounds = window.getNormalBounds();
          const matched = screen.getDisplayMatching(bounds);
          if (!matched) return;
          const value = { v: 1, width: bounds.width, height: bounds.height,
            maximized: window.isMaximized(), displayId: matched.id };
          if (!validState(value)) return;
          const signature = JSON.stringify(value);
          if (signature === lastSaved) return;
          const current = readState();
          if (!current.writable) return;
          const data = JSON.stringify({ ...current.value, ...value }) + '\n';
          if (Buffer.byteLength(data) > MAX_STATE_BYTES) return;
          const fd = openSync(temporary, 'wx', 0o600);
          created = true;
          try { writeFileSync(fd, data); fsyncSync(fd); } finally { closeSync(fd); }
          profile.verify();
          renameSync(temporary, path);
          created = false;
          lastSaved = signature;
        } catch { warn('无法保存窗口尺寸，下次启动可能使用原尺寸'); }
        finally {
          if (created) {
            try { profile.verify(); unlinkSync(temporary); } catch { /* 保留原尺寸记录。 */ }
          }
        }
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
