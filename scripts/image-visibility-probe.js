// 仅smoke脚本注入；保持布局与生产加载／decode，仅改变img的CSS可见性。
(() => {
  const mode = '__IMAGE_VISIBILITY_MODE__';
  const protocol = 'ANIMEWALLPAPER_IMAGE_VISIBILITY_V1';
  let style;
  const report = {protocol, mode, checks:0, images:0, mismatches:0};
  return {
    enabled: mode !== 'default',
    configure() {
      if (!['visible', 'hidden'].includes(mode) || style) throw new Error('image-visibility-mode');
      style = document.createElement('style');
      style.textContent = `.post-card .preview img { visibility: ${mode} !important; }`;
      document.head.append(style);
    },
    observe(images) {
      if (!style?.isConnected || !images.length || images.length > 256 || report.checks >= 60) throw new Error('image-visibility-observation');
      report.checks++;
      for (const image of images) {
        const rect = image.getBoundingClientRect();
        report.images++;
        if (!image.complete || image.naturalWidth <= 0 || image.naturalHeight <= 0
          || image.dataset.decoded !== 'true' || rect.width <= 0 || rect.height <= 0
          || getComputedStyle(image).visibility !== mode) report.mismatches++;
      }
      return {...report};
    },
  };
})()
