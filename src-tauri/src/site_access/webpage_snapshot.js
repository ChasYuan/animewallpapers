// 在独立脚本世界读取DOM；不调用页面函数，不读取Cookie／存储，不发网络请求。
(() => {
  const max = 500000;
  const result = (kind, html = '') => JSON.stringify({kind, html});
  if (/just a moment|security verification/i.test(document.title) || document.querySelector('#challenge-form, #cf-challenge-running')) return result('challenge');
  const root = document.querySelector('#post-list');
  if (!root) return result('layout');
  let html = '<html><head><title>Posts</title></head><body><div id="post-list"><div class="content">';
  const list = root.querySelector('#post-list-posts');
  if (list) {
    const items = list.querySelectorAll('li');
    if (items.length > 100) return result('limit');
    html += '<ul id="post-list-posts">';
    for (const item of items) {
      if (!/^p[1-9][0-9]{0,15}$/.test(item.id)) return result('layout');
      html += '<li id="' + item.id + '"></li>';
    }
    html += '</ul>';
  } else {
    const paragraphs = root.querySelectorAll('.content p');
    if (paragraphs.length > 100) return result('limit');
    if (![...paragraphs].some(p => p.textContent.trim() === 'Nobody here but us chickens!')) return result('layout');
    html += '<div><p>Nobody here but us chickens!</p></div>';
  }
  const paginator = root.querySelector('#paginator');
  if (paginator) {
    html += '<div id="paginator"><div class="pagination">';
    const next = paginator.querySelector('a.next_page');
    if (next) {
      const href = next.getAttribute('href') || '';
      if (href.length > 2048) return result('limit');
      const escaped = href.replaceAll('&','&amp;').replaceAll('"','&quot;').replaceAll('<','&lt;');
      html += '<a class="next_page" rel="next" href="' + escaped + '">Next</a>';
    }
    html += '</div></div>';
  }
  html += '</div></div>';
  const scripts = document.querySelectorAll('script:not([src])');
  if (scripts.length > 256) return result('limit');
  for (const script of scripts) {
    const text = script.textContent;
    if (text.length > max) return result('limit');
    for (const line of text.split('\n')) {
      const trimmed = line.trim();
      if (trimmed.startsWith('Post.register(') || trimmed.startsWith('Post.register_tags(')) {
        if (trimmed.length > 131072 || html.length + trimmed.length > max) return result('limit');
        html += '<script>' + trimmed + '</script>';
      }
    }
  }
  return result('ready', html + '</body></html>');
})()
