// 标题区由Svelte绘制；窗口按钮保留原生行为，不开放窗口控制IPC。
const HEIGHT = 48;
function overlayStyle(theme, systemDark) {
  const dark = theme === 'dark' || theme === 'system' && systemDark;
  return { color: '#00000000', symbolColor: dark ? '#e1eaf5' : '#203345', height: HEIGHT };
}
function attachTitlebar(window, nativeTheme) {
  let theme = 'system';
  const update = () => {
    if (!window.isDestroyed()) window.setTitleBarOverlay(overlayStyle(theme, nativeTheme.shouldUseDarkColors));
  };
  nativeTheme.on('updated', update);
  window.once('closed', () => nativeTheme.removeListener('updated', update));
  return args => {
    if (!args || typeof args !== 'object' || Array.isArray(args) || Object.keys(args).length !== 1
      || !Object.hasOwn(args, 'theme') || !['system', 'light', 'dark'].includes(args.theme))
      throw { code: 'invalid_input', message: '标题栏主题无效' };
    theme = args.theme;
    update();
    // 使用原生标题，恢复副本保留其独立身份，不读取页面内容。
    return { title: window.getTitle() };
  };
}
module.exports = { overlayStyle, attachTitlebar };
