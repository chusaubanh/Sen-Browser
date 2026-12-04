(() => {
  if (window.__senProbe) return;
  window.__senProbe = true;
  const log = (...a) => console.error('SENPERF ' + a.join(' '));
  const H264_ONLY = __SEN_H264__;
  const BAD = /vp0?9|vp8|av01|av1/i;
  const t0 = performance.now();
  let fetches = 0, xhrs = 0;
  const f0 = window.fetch;
  window.fetch = function () { fetches++; return f0.apply(this, arguments); };
  const o0 = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function () { xhrs++; return o0.apply(this, arguments); };
  if (window.MediaSource) {
    const seen = new Set();
    const its = MediaSource.isTypeSupported.bind(MediaSource);
    MediaSource.isTypeSupported = (t) => {
      let r = its(t);
      if (H264_ONLY && BAD.test(t)) r = false;
      if (!seen.has(t)) { seen.add(t); log('isTypeSupported', JSON.stringify(t), r); }
      return r;
    };
    const asb = MediaSource.prototype.addSourceBuffer;
    MediaSource.prototype.addSourceBuffer = function (t) { log('addSourceBuffer', JSON.stringify(t)); return asb.call(this, t); };
  } else log('no MediaSource');
  const cpt = HTMLMediaElement.prototype.canPlayType;
  HTMLMediaElement.prototype.canPlayType = function (t) {
    if (H264_ONLY && BAD.test(t)) return '';
    return cpt.call(this, t);
  };
  if (H264_ONLY && navigator.mediaCapabilities && navigator.mediaCapabilities.decodingInfo) {
    const di = navigator.mediaCapabilities.decodingInfo.bind(navigator.mediaCapabilities);
    navigator.mediaCapabilities.decodingInfo = (c) => {
      const ct = (c.video && c.video.contentType) || '';
      if (BAD.test(ct)) return Promise.resolve({ supported: false, smooth: false, powerEfficient: false });
      return di(c);
    };
  }
  addEventListener('load', () => {
    for (const t of ['video/mp4; codecs="avc1.640028"', 'video/webm; codecs="vp9"', 'video/webm; codecs="vp09.00.40.08"', 'video/mp4; codecs="av01.0.08M.08"', 'audio/mp4; codecs="mp4a.40.2"', 'audio/webm; codecs="opus"'])
      log('canPlayType', JSON.stringify(t), JSON.stringify(document.createElement('video').canPlayType(t)));
  });
  try {
    let lcp = 0;
    new PerformanceObserver((l) => { for (const e of l.getEntries()) lcp = e.startTime; }).observe({ type: 'largest-contentful-paint', buffered: true });
    setTimeout(() => {
      const n = performance.getEntriesByType('navigation')[0] || {};
      const r = (x) => Math.round(x || 0);
      log('nav', location.hostname, 'responseStart', r(n.responseStart), 'dcl', r(n.domContentLoadedEventEnd), 'load', r(n.loadEventEnd), 'lcp', r(lcp), 'fetch', fetches, 'xhr', xhrs, 'resources', performance.getEntriesByType('resource').length);
    }, 6000);
  } catch (e) { log('lcp-err', e); }
  let rafs = 0, vfcs = 0, hooked = new WeakSet();
  const raf = () => { rafs++; requestAnimationFrame(raf); };
  requestAnimationFrame(raf);
  const hook = (v) => {
    if (hooked.has(v) || !v.requestVideoFrameCallback) return;
    hooked.add(v);
    const cb = () => { vfcs++; v.requestVideoFrameCallback(cb); };
    v.requestVideoFrameCallback(cb);
  };
  let longMs = 0, longN = 0;
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) { longN++; longMs += e.duration; } }).observe({ type: 'longtask', buffered: true }); } catch (e) {}
  addEventListener('load', () => setTimeout(() => {
    const b0 = performance.now(); let x = 0; for (let i = 0; i < 3e7; i++) x += Math.sqrt(i);
    const arr = Array.from({ length: 2e5 }, (_, i) => (i * 7919) % 10007); arr.sort((a, b) => a - b);
    log('bench-js-ms', Math.round(performance.now() - b0));
  }, 1500));
  let sec = 0;
  const iv = setInterval(() => {
    sec++;
    if (sec % 3 === 0) log('raf', 't=' + sec, 'rAF/s=' + rafs, 'longtasks=' + longN + '/' + Math.round(longMs) + 'ms', 'visible=' + document.visibilityState);
    for (const v of document.querySelectorAll('video')) {
      if (!(v.currentTime > 0) || v.paused) continue;
      hook(v);
      const q = v.getVideoPlaybackQuality ? v.getVideoPlaybackQuality() : {};
      const src = v.currentSrc || '';
      const mime = (src.match(/[?&]mime=([^&]+)/) || [])[1] || (src.startsWith('blob:') ? 'blob(MSE)' : '?');
      const itag = (src.match(/[?&]itag=(\d+)/) || [])[1] || '';
      log('video', 't=' + sec, 'ct=' + v.currentTime.toFixed(2), v.videoWidth + 'x' + v.videoHeight, 'total=' + q.totalVideoFrames, 'dropped=' + q.droppedVideoFrames, 'rAF/s=' + rafs, 'videoFrames/s=' + vfcs, 'mime=' + decodeURIComponent(mime), 'itag=' + itag);
    }
    rafs = 0; vfcs = 0;
    if (sec > 40) clearInterval(iv);
  }, 1000);
})();
