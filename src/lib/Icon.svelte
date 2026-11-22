<script lang="ts">
  let { name, size = 20 }: { name: keyof typeof paths; size?: number } = $props();
  // 本地绘制的统一线性图标，不依赖远程字体或外部资源。
  const paths = {
    back: 'M19 12H5m7-7-7 7 7 7',
    forward: 'M5 12h14m-7-7 7 7-7 7',
    search: 'm16 16 5 5M18 10a8 8 0 1 1-16 0 8 8 0 0 1 16 0',
    help: 'M9 8a3 3 0 0 1 6 0c0 2-3 2-3 5m0 3v.01M22 12a10 10 0 1 1-20 0 10 10 0 0 1 20 0',
    settings: 'm9 3-.6 2.2-2 .8-2-.6-2 3.4 1.5 1.6v2.3L2.4 14l2 3.4 2-.6 2 .9L9 20h4l.6-2.3 2-.9 2 .6 2-3.4-1.5-1.3v-2.3L19.6 9l-2-3.4-2 .6-2-.8L13 3Zm5 8.5a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
    account: 'M4 21v-2a8 8 0 0 1 16 0v2M16 7a4 4 0 1 1-8 0 4 4 0 0 1 8 0',
    download: 'M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5',
    refresh: 'M20 8a9 9 0 1 0 1 7M20 3v5h-5',
    stop: 'M6 6h12v12H6Z',
    shuffle: 'M3 6h3c4 0 8 12 12 12h3m-3-3 3 3-3 3M3 18h3c2 0 3.5-2 5-4.5M14 8c1.5-1.5 2.5-2 4-2h3m-3-3 3 3-3 3',
    history: 'M3 11a9 9 0 1 1 2 7M3 5v6h6m3-4v5l3 2',
    edit: 'm4 16-1 5 5-1L20 8l-4-4Zm9-9 4 4',
    trash: 'M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7',
    filter: 'M4 7h16M4 17h16M8 4v6m8 4v6',
    library: 'M4 4v16m5-16v16m5-16v16m3-15 4 14',
    popular: 'm3 17 6-6 4 4 8-10m-6 0h6v6',
    latest: 'm12 3 2.5 6.5L21 12l-6.5 2.5L12 21l-2.5-6.5L3 12l6.5-2.5Z',
    bookmark: 'M6 3h12v18l-6-4-6 4Z',
    close: 'm6 6 12 12M6 18 18 6',
    palette: 'M12 3a9 9 0 1 0 0 18h1a2 2 0 0 0 1.5-3.3 2 2 0 0 1 1.5-3.2h2a3 3 0 0 0 3-3C21 7 17 3 12 3Zm-5 9v.01M9 8v.01M14 7v.01M17 10v.01',
    group: 'M2 20v-2a5 5 0 0 1 5-5h2a5 5 0 0 1 5 5v2m4-7a5 5 0 0 1 4 5v2M11 7a3 3 0 1 1-6 0 3 3 0 0 1 6 0Zm5-3a3 3 0 0 1 0 6',
    flag: 'M5 21V4c4-3 8 3 14 0v10c-6 3-10-3-14 0',
    star: 'm12 3 2.8 5.7 6.3.9-4.6 4.5 1.1 6.3-5.6-3-5.6 3 1.1-6.3-4.6-4.5 6.3-.9Z',
  };
</script>

<svg class="ui-icon" aria-hidden="true" focusable="false" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d={paths[name]} /></svg>
