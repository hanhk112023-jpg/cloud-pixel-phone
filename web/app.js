(() => {
  'use strict';

  // =========================================================================
  // BINARY PROTOCOL CONSTANTS (KHỚP 100% VỚI src/protocol.rs)
  // =========================================================================
  const S2C_H264_CONFIG = 0x01;
  const S2C_H264_FRAME = 0x02;
  const S2C_JPEG_FRAME = 0x03;
  const S2C_PONG = 0x04;

  const C2S_TOUCH = 0x10;
  const C2S_KEY = 0x11;
  const C2S_SCROLL = 0x12;
  const C2S_PING = 0x13;
  const C2S_ACTION = 0x14;
  const C2S_TEXT = 0x15;
  const C2S_QUALITY = 0x16;

  const TOUCH_DOWN = 0;
  const TOUCH_UP = 1;
  const TOUCH_MOVE = 2;
  const TOUCH_PTR_DOWN = 5;
  const TOUCH_PTR_UP = 6;

  // =========================================================================
  // DOM REFERENCES
  // =========================================================================
  const appEl = document.getElementById('ugApp');
  const canvas = document.getElementById('phoneCanvas');
  const ctx = canvas.getContext('2d', { alpha: false, desynchronized: true });
  const phoneFrame = document.getElementById('phoneFrame');
  const canvasOverlay = document.getElementById('canvasOverlay');
  const connectingOverlay = document.getElementById('connectingOverlay');
  const connectingText = document.getElementById('connectingText');
  const dropOverlay = document.getElementById('dropOverlay');
  const demoRibbon = document.getElementById('demoRibbon');
  const connDot = document.getElementById('connDot');

  const hudPing = document.getElementById('hudPing');
  const hudFps = document.getElementById('hudFps');
  const hudBitrate = document.getElementById('hudBitrate');
  const hudCodec = document.getElementById('hudCodec');
  const signalBars = document.getElementById('signalBars');
  const qualitySelect = document.getElementById('qualitySelect');

  const topDeviceName = document.getElementById('topDeviceName');
  const topAndroidVer = document.getElementById('topAndroidVer');
  const cardDeviceModel = document.getElementById('cardDeviceModel');
  const cardServerNode = document.getElementById('cardServerNode');
  const cardBattery = document.getElementById('cardBattery');
  const cardModeBadge = document.getElementById('cardModeBadge');
  const cardUptime = document.getElementById('cardUptime');
  const cardCurrentApp = document.getElementById('cardCurrentApp');
  const cardResolution = document.getElementById('cardResolution');

  const pingChart = document.getElementById('pingChart');
  const pingCtx = pingChart.getContext('2d');
  const statAvgPing = document.getElementById('statAvgPing');
  const statJitter = document.getElementById('statJitter');
  const statEncode = document.getElementById('statEncode');
  const vnEdgePop = document.getElementById('vnEdgePop');
  const routeAdvice = document.getElementById('routeAdvice');

  const modalBackdrop = document.getElementById('modalBackdrop');
  const toastEl = document.getElementById('ugToast');

  // =========================================================================
  // STREAMING & LATENCY STATE
  // =========================================================================
  let ws = null;
  let reconnectTimer = null;
  let pingTimer = null;
  let pingSamples = [];
  let clientFrameCount = 0;
  let clientFpsStart = performance.now();

  // WebCodecs H.264 Ultra-Low-Latency Decoder
  let videoDecoder = null;
  let h264SpsPps = null;
  let h264Configured = false;
  let h264WaitingKeyframe = true;
  let jpegDecoding = false;
  let pendingJpegBuf = null;

  const mPing = document.getElementById('mPing');
  const mFps = document.getElementById('mFps');
  const mFitBtn = document.getElementById('mFitBtn');
  const fitLabel = document.getElementById('fitLabel');
  const qFitText = document.getElementById('qFitText');
  const sheetStatsLine = document.getElementById('sheetStatsLine');

  // Chế độ hiển thị: 'fill' (tràn viền trên điện thoại/iOS) hoặc 'contain' (vừa khít chuẩn tỷ lệ)
  const params = new URLSearchParams(location.search);
  const isEmbeddedApp = params.get('app') === 'ios' || params.get('mode') === 'mobile';
  const isPhoneViewport = window.innerWidth <= 768 || isEmbeddedApp;
  let displayFit = localStorage.getItem('ug_display_fit') || (isPhoneViewport ? 'fill' : 'contain');

  if (isEmbeddedApp) {
    appEl.classList.add('mobile-edge');
  }
  if (window.innerWidth <= 920) {
    appEl.classList.add('sidebar-collapsed');
  }

  function applyDisplayFit(mode) {
    displayFit = mode === 'fill' ? 'fill' : 'contain';
    localStorage.setItem('ug_display_fit', displayFit);
    phoneFrame.classList.toggle('fit-fill', displayFit === 'fill');
    phoneFrame.classList.toggle('fit-contain', displayFit === 'contain');
    const txt = displayFit === 'fill' ? 'Tràn viền' : 'Vừa khít';
    if (fitLabel) fitLabel.textContent = txt;
    if (mFitBtn) mFitBtn.textContent = txt;
    if (qFitText) qFitText.textContent = txt;
  }
  applyDisplayFit(displayFit);

  // Detect Cloudflare Edge POP (SGN / HAN / HKG / SIN) if running behind CF Tunnel
  detectCloudflarePop();

  async function detectCloudflarePop() {
    try {
      const resp = await fetch('/cdn-cgi/trace', { cache: 'no-store' });
      if (resp.ok) {
        const text = await resp.text();
        const colo = (text.match(/colo=([A-Z]+)/) || [])[1];
        if (colo) {
          vnEdgePop.textContent = `POP: ${colo}`;
        }
      }
    } catch (_) {
      vnEdgePop.textContent = 'POP: Local';
    }
  }

  // =========================================================================
  // WEBSOCKET CONNECTION (SINGLE MULTIPLEXED BINARY CHANNEL)
  // =========================================================================
  let reconnectAttempts = 0;
  let liveCheckInFlight = false;
  const LIVE_URL_FEED = 'https://raw.githubusercontent.com/hanhk112023-jpg/cloud-pixel-phone/live/url.txt';

  function connectWs() {
    if (reconnectTimer) {
      clearTimeout(reconnectTimer);
      reconnectTimer = null;
    }
    if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) {
      return;
    }

    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    const url = `${proto}//${location.host}/ws/stream`;
    connectingOverlay.classList.remove('hidden');
    connectingText.textContent = reconnectAttempts > 2
      ? 'Đang dò phiên 24/7 mới & tự động nối lại...'
      : 'Đang kết nối luồng siêu tốc Rust...';

    ws = new WebSocket(url);
    ws.binaryType = 'arraybuffer';

    ws.onopen = () => {
      reconnectAttempts = 0;
      connDot.className = 'live-dot connected';
      connectingText.textContent = 'Đã mở kênh nhị phân · Đang nhận khung hình...';
      sendPing();
      if (pingTimer) clearInterval(pingTimer);
      pingTimer = setInterval(sendPing, 1400);
    };

    ws.onmessage = (evt) => {
      if (typeof evt.data === 'string') {
        handleServerJson(evt.data);
      } else {
        handleServerBinary(evt.data);
      }
    };

    ws.onclose = () => {
      connDot.className = 'live-dot error';
      if (pingTimer) clearInterval(pingTimer);
      reconnectAttempts++;
      connectingOverlay.classList.remove('hidden');

      // Nếu đang dùng Cloudflare Quick Tunnel & phiên cũ vừa kết thúc -> tự động nhảy sang link 24/7 mới!
      if (location.hostname.endsWith('.trycloudflare.com') && reconnectAttempts >= 3) {
        connectingText.textContent = 'Phiên vừa chuyển tiếp 24/7 — đang tự động nối sang link mới...';
        checkNext247Session();
        reconnectTimer = setTimeout(connectWs, 5000);
      } else {
        connectingText.textContent = 'Mất kết nối — đang tự động kết nối lại sau 1.2s...';
        reconnectTimer = setTimeout(connectWs, 1200);
      }
    };

    ws.onerror = () => {
      connDot.className = 'live-dot error';
    };
  }

  async function checkNext247Session() {
    if (liveCheckInFlight) return;
    liveCheckInFlight = true;
    try {
      const resp = await fetch(`${LIVE_URL_FEED}?t=${Date.now()}`, { cache: 'no-store' });
      if (resp.ok) {
        const nextUrl = (await resp.text()).trim();
        if (nextUrl.startsWith('https://') && !nextUrl.startsWith(location.origin)) {
          const pingResp = await fetch(`${nextUrl}/api/ping`, { cache: 'no-store' }).catch(() => null);
          if (pingResp && pingResp.ok) {
            showToast('Phiên 24/7 mới đã sẵn sàng — đang tự chuyển kết nối...');
            location.replace(nextUrl + location.search);
          }
        }
      }
    } catch (_) {
    } finally {
      liveCheckInFlight = false;
    }
  }

  function wsSendBinary(buf) {
    if (ws && ws.readyState === WebSocket.OPEN) {
      ws.send(buf);
      return true;
    }
    return false;
  }

  function sendPing() {
    const buf = new ArrayBuffer(9);
    const dv = new DataView(buf);
    dv.setUint8(0, C2S_PING);
    dv.setBigUint64(1, BigInt(Math.round(performance.now())), false);
    wsSendBinary(buf);
  }

  // =========================================================================
  // BINARY STREAM DECODER (WEBCODECS H.264 0-BUFFER + JPEG FALLBACK)
  // =========================================================================
  function handleServerBinary(arrayBuffer) {
    const view = new DataView(arrayBuffer);
    if (arrayBuffer.byteLength < 2) return;
    const tag = view.getUint8(0);

    if (tag === S2C_PONG && arrayBuffer.byteLength >= 17) {
      const sentTs = Number(view.getBigUint64(1, false));
      const rtt = Math.max(1, Math.round(performance.now() - sentTs));
      if (rtt < 5000) {
        recordPing(rtt);
      }
      return;
    }

    if (tag === S2C_H264_CONFIG && arrayBuffer.byteLength > 6) {
      const w = view.getUint16(1, false);
      const h = view.getUint16(3, false);
      const nal = new Uint8Array(arrayBuffer, 6);
      h264SpsPps = new Uint8Array(nal);
      updateCanvasDimensions(w, h);
      initWebCodecsDecoder(h264SpsPps, w, h);
      return;
    }

    if (tag === S2C_H264_FRAME && arrayBuffer.byteLength > 18) {
      const isKey = (view.getUint8(1) & 1) === 1;
      const ptsUs = Number(view.getBigUint64(2, false));
      const payload = new Uint8Array(arrayBuffer, 18);
      decodeH264Frame(isKey, ptsUs, payload);
      return;
    }

    if (tag === S2C_JPEG_FRAME && arrayBuffer.byteLength > 17) {
      const w = view.getUint16(1, false);
      const h = view.getUint16(3, false);
      updateCanvasDimensions(w, h);
      const jpegSlice = new Uint8Array(arrayBuffer, 17);
      renderJpegFast(jpegSlice);
    }
  }

  function updateCanvasDimensions(w, h) {
    if (!w || !h) return;
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
      const isLandscape = w > h;
      phoneFrame.classList.toggle('landscape', isLandscape);
      phoneFrame.style.setProperty('--phone-ratio', `${w} / ${h}`);
      cardResolution.textContent = `${w}×${h}`;
    }
  }

  function extractAvcCodecString(annexB) {
    // Tìm SPS NAL (type 7: 0x67 / (byte & 0x1f) === 7) để tạo chuỗi codec avc1.PPCCLL chuẩn xác
    for (let i = 0; i < annexB.length - 5; i++) {
      const isStart4 = annexB[i] === 0 && annexB[i + 1] === 0 && annexB[i + 2] === 0 && annexB[i + 3] === 1;
      const isStart3 = annexB[i] === 0 && annexB[i + 1] === 0 && annexB[i + 2] === 1;
      if (isStart4 || isStart3) {
        const nalIdx = isStart4 ? i + 4 : i + 3;
        if ((annexB[nalIdx] & 0x1f) === 7 && nalIdx + 3 < annexB.length) {
          const hex = (n) => n.toString(16).padStart(2, '0');
          return `avc1.${hex(annexB[nalIdx + 1])}${hex(annexB[nalIdx + 2])}${hex(annexB[nalIdx + 3])}`;
        }
      }
    }
    return 'avc1.42e01f';
  }

  let pendingVideoFrame = null;
  let videoRafScheduled = false;
  let lastVideoResetAt = 0;

  function renderPendingVideoFrame() {
    videoRafScheduled = false;
    const frame = pendingVideoFrame;
    if (!frame) return;
    pendingVideoFrame = null;
    try {
      connectingOverlay.classList.add('hidden');
      const fw = frame.displayWidth || frame.codedWidth || canvas.width;
      const fh = frame.displayHeight || frame.codedHeight || canvas.height;
      if (fw > 0 && fh > 0 && (canvas.width !== fw || canvas.height !== fh)) {
        updateCanvasDimensions(fw, fh);
      }
      ctx.drawImage(frame, 0, 0, canvas.width, canvas.height);
      bumpClientFps();
    } finally {
      frame.close();
    }
  }

  function requestVideoResetThrottled() {
    const now = performance.now();
    if (now - lastVideoResetAt < 5000) return;
    lastVideoResetAt = now;
    sendQuickAction(11);
  }

  function initWebCodecsDecoder(spsPps, w, h) {
    if (!('VideoDecoder' in window)) {
      hudCodec.textContent = 'Trình duyệt không hỗ trợ WebCodecs';
      return;
    }
    try {
      if (pendingVideoFrame) {
        try { pendingVideoFrame.close(); } catch (_) {}
        pendingVideoFrame = null;
      }
      if (videoDecoder) {
        try { videoDecoder.close(); } catch (_) {}
      }
      videoDecoder = new VideoDecoder({
        output: (frame) => {
          // Giữ khung hình mới nhất để vẽ đúng nhịp VSync 60Hz (tránh giật/lệch nhịp FPS trên iPhone)
          if (pendingVideoFrame) {
            try { pendingVideoFrame.close(); } catch (_) {}
          }
          pendingVideoFrame = frame;
          if (!videoRafScheduled) {
            videoRafScheduled = true;
            requestAnimationFrame(renderPendingVideoFrame);
          }
        },
        error: () => {
          h264WaitingKeyframe = true;
          // Chờ IDR tự nhiên mỗi 1 giây; chỉ reset nếu bộ giải mã bị đóng hoàn toàn
          if (h264SpsPps && deviceW > 0 && deviceH > 0) {
            setTimeout(() => initWebCodecsDecoder(h264SpsPps, deviceW, deviceH), 50);
          }
          requestVideoResetThrottled();
        }
      });

      const codec = extractAvcCodecString(spsPps);
      videoDecoder.configure({
        codec,
        codedWidth: w,
        codedHeight: h,
        optimizeForLatency: true,
        hardwareAcceleration: 'prefer-hardware'
      });
      h264Configured = true;
      h264WaitingKeyframe = true;
      hudCodec.textContent = `H.264 GPU (${codec})`;
    } catch (err) {
      console.warn('WebCodecs configure error:', err);
      h264Configured = false;
    }
  }

  function decodeH264Frame(isKey, ptsUs, payload) {
    if (!videoDecoder || !h264Configured || videoDecoder.state !== 'configured') return;

    // TUYỆT ĐỐI KHÔNG bỏ lẻ P-frame giữa GOP (sẽ làm nhoè/vỡ hình nặng cho tới IDR kế tiếp)!
    // Chỉ xả hàng đợi khi quá tải nặng (>12 khung) và BẮT BUỘC đợi IDR keyframe sạch kế tiếp (1 giây)
    if (videoDecoder.decodeQueueSize > 12 && !isKey) {
      h264WaitingKeyframe = true;
      return;
    }
    if (h264WaitingKeyframe && !isKey) {
      return;
    }

    let chunkData = payload;
    if (isKey && h264SpsPps) {
      const merged = new Uint8Array(h264SpsPps.length + payload.length);
      merged.set(h264SpsPps, 0);
      merged.set(payload, h264SpsPps.length);
      chunkData = merged;
      h264WaitingKeyframe = false;
    }

    try {
      const chunk = new EncodedVideoChunk({
        type: isKey ? 'key' : 'delta',
        timestamp: ptsUs,
        data: chunkData
      });
      videoDecoder.decode(chunk);
    } catch (_) {
      h264WaitingKeyframe = true;
      requestVideoResetThrottled();
    }
  }

  function renderJpegFast(jpegBytes) {
    if (jpegDecoding) {
      // Giữ khung mới nhất, bỏ khung cũ để không bao giờ trễ hình
      pendingJpegBuf = jpegBytes;
      return;
    }
    jpegDecoding = true;
    const blob = new Blob([jpegBytes], { type: 'image/jpeg' });
    createImageBitmap(blob)
      .then((bmp) => {
        connectingOverlay.classList.add('hidden');
        ctx.drawImage(bmp, 0, 0, canvas.width, canvas.height);
        bmp.close();
        bumpClientFps();
      })
      .catch(() => {})
      .finally(() => {
        jpegDecoding = false;
        if (pendingJpegBuf) {
          const next = pendingJpegBuf;
          pendingJpegBuf = null;
          renderJpegFast(next);
        }
      });
  }

  function bumpClientFps() {
    clientFrameCount++;
    const now = performance.now();
    if (now - clientFpsStart >= 1000) {
      const fps = Math.round((clientFrameCount * 1000) / (now - clientFpsStart));
      hudFps.textContent = String(fps);
      if (mFps) mFps.textContent = `${fps} FPS`;
      clientFrameCount = 0;
      clientFpsStart = now;
    }
  }

  // =========================================================================
  // SERVER JSON TELEMETRY & CLIPBOARD SYNC
  // =========================================================================
  function syncQualityChips(presetId) {
    document.querySelectorAll('.sq-chip').forEach((chip) => {
      chip.classList.toggle('active', Number(chip.getAttribute('data-preset')) === Number(presetId));
    });
  }

  function handleServerJson(raw) {
    let msg;
    try {
      msg = JSON.parse(raw);
    } catch (_) {
      return;
    }

    if (msg.type === 'stream_info') {
      topDeviceName.textContent = msg.device_label;
      topAndroidVer.textContent = `Android ${msg.android_version}`;
      cardDeviceModel.textContent = msg.device_label;
      cardServerNode.textContent = msg.server_node;
      hudCodec.textContent = msg.codec;
      cardModeBadge.textContent = msg.mode === 'scrcpy_h264' ? 'H.264 60FPS' : msg.is_demo ? 'Demo 60FPS' : 'TurboJPEG';
      qualitySelect.value = String(msg.preset_id);
      syncQualityChips(msg.preset_id);
      if (sheetStatsLine) {
        sheetStatsLine.textContent = `${msg.device_label} · ${msg.preset_label}`;
      }
      demoRibbon.hidden = !msg.is_demo;
      updateCanvasDimensions(msg.width, msg.height);
    } else if (msg.type === 'telemetry') {
      hudBitrate.textContent = msg.bitrate_kbps >= 1000
        ? `${(msg.bitrate_kbps / 1000).toFixed(1)} Mbps`
        : `${msg.bitrate_kbps} Kbps`;
      statEncode.textContent = `${msg.encode_ms.toFixed(1)} ms`;
      cardBattery.textContent = `${msg.battery}%`;
      cardCurrentApp.textContent = msg.current_app || 'AOSP Launcher';
      cardUptime.textContent = formatUptime(msg.uptime_secs);
    } else if (msg.type === 'clipboard' && msg.text) {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(msg.text).catch(() => {});
      }
      showToast('Đã đồng bộ Clipboard từ điện thoại');
    } else if (msg.type === 'toast' && msg.message) {
      showToast(msg.message);
    }
  }

  function formatUptime(secs) {
    const h = Math.floor(secs / 3600).toString().padStart(2, '0');
    const m = Math.floor((secs % 3600) / 60).toString().padStart(2, '0');
    const s = Math.floor(secs % 60).toString().padStart(2, '0');
    return `${h}:${m}:${s}`;
  }

  // =========================================================================
  // VN PING TELEMETRY & SPARKLINE GRAPH
  // =========================================================================
  function recordPing(rtt) {
    pingSamples.push(rtt);
    if (pingSamples.length > 36) pingSamples.shift();

    hudPing.textContent = `${rtt} ms`;
    if (mPing) mPing.textContent = `${rtt}ms`;
    signalBars.className = 'signal-bars ' + (
      rtt < 60 ? 'good' : rtt < 140 ? 'fair' : rtt < 230 ? 'warn' : 'poor'
    );

    const avg = Math.round(pingSamples.reduce((a, b) => a + b, 0) / pingSamples.length);
    let jitterSum = 0;
    for (let i = 1; i < pingSamples.length; i++) {
      jitterSum += Math.abs(pingSamples[i] - pingSamples[i - 1]);
    }
    const jitter = pingSamples.length > 1 ? Math.round(jitterSum / (pingSamples.length - 1)) : 0;

    statAvgPing.textContent = `${avg} ms`;
    statJitter.textContent = `${jitter} ms`;

    if (avg < 60) {
      routeAdvice.textContent = 'Đường truyền cực tốt (<60ms) — mượt như máy cầm tay.';
    } else if (avg < 150) {
      routeAdvice.textContent = 'Độ trễ ổn định — chế độ Siêu Mượt VN giữ điều khiển nhạy tức thì.';
    } else {
      routeAdvice.textContent = 'Mạng quốc tế hơi cao — khuyên chọn chế độ "Siêu Mượt VN" hoặc "Tiết Kiệm".';
    }

    drawPingChart();
  }

  function drawPingChart() {
    const w = pingChart.width;
    const h = pingChart.height;
    pingCtx.clearRect(0, 0, w, h);
    if (pingSamples.length < 2) return;

    const maxVal = Math.max(80, ...pingSamples) * 1.15;
    const stepX = w / (pingSamples.length - 1);

    pingCtx.beginPath();
    pingSamples.forEach((v, idx) => {
      const x = idx * stepX;
      const y = h - 6 - (v / maxVal) * (h - 14);
      if (idx === 0) pingCtx.moveTo(x, y);
      else pingCtx.lineTo(x, y);
    });
    pingCtx.strokeStyle = '#0ea5e9';
    pingCtx.lineWidth = 2;
    pingCtx.stroke();

    pingCtx.lineTo(w, h);
    pingCtx.lineTo(0, h);
    pingCtx.closePath();
    const grad = pingCtx.createLinearGradient(0, 0, 0, h);
    grad.addColorStop(0, 'rgba(14, 165, 233, 0.28)');
    grad.addColorStop(1, 'rgba(14, 165, 233, 0.0)');
    pingCtx.fillStyle = grad;
    pingCtx.fill();
  }

  // =========================================================================
  // ULTRA-SMOOTH TOUCH, MULTI-TOUCH PINCH, SCROLL & KEYBOARD ENGINE
  // =========================================================================
  let pointerDown = false;
  let pinchMode = false;
  let lastMoveSentAt = 0;
  let queuedMove = null;
  let pickingAutoTarget = false;

  function toNormCoords(clientX, clientY) {
    const rect = canvas.getBoundingClientRect();
    let imgLeft = rect.left;
    let imgTop = rect.top;
    let imgW = rect.width;
    let imgH = rect.height;

    // Khi ở chế độ Vừa khít (contain), tính chính xác vùng ảnh thật loại trừ viền đen để chạm chuẩn 100%
    if (displayFit === 'contain' && canvas.width > 0 && canvas.height > 0) {
      const contentRatio = canvas.width / canvas.height;
      const boxRatio = rect.width / rect.height;
      if (boxRatio > contentRatio) {
        imgW = rect.height * contentRatio;
        imgLeft = rect.left + (rect.width - imgW) / 2;
      } else {
        imgH = rect.width / contentRatio;
        imgTop = rect.top + (rect.height - imgH) / 2;
      }
    }

    const nx = Math.max(0, Math.min(1, (clientX - imgLeft) / Math.max(1, imgW)));
    const ny = Math.max(0, Math.min(1, (clientY - imgTop) / Math.max(1, imgH)));
    return {
      xNorm: Math.round(nx * 65535),
      yNorm: Math.round(ny * 65535),
      relX: Math.max(0, Math.min(1, (clientX - rect.left) / Math.max(1, rect.width))),
      relY: Math.max(0, Math.min(1, (clientY - rect.top) / Math.max(1, rect.height)))
    };
  }

  function sendTouch(action, pointerId, xNorm, yNorm, pressure = 0xffff) {
    const buf = new ArrayBuffer(9);
    const dv = new DataView(buf);
    dv.setUint8(0, C2S_TOUCH);
    dv.setUint8(1, action);
    dv.setUint8(2, pointerId);
    dv.setUint16(3, xNorm, false);
    dv.setUint16(5, yNorm, false);
    dv.setUint16(7, pressure, false);
    wsSendBinary(buf);
  }

  function sendScroll(xNorm, yNorm, hScroll, vScroll) {
    const buf = new ArrayBuffer(9);
    const dv = new DataView(buf);
    dv.setUint8(0, C2S_SCROLL);
    dv.setUint16(1, xNorm, false);
    dv.setUint16(3, yNorm, false);
    dv.setInt16(5, Math.max(-32000, Math.min(32000, Math.round(hScroll * 100))), false);
    dv.setInt16(7, Math.max(-32000, Math.min(32000, Math.round(vScroll * 100))), false);
    wsSendBinary(buf);
  }

  function sendKey(keycode, action = 2, meta = 0) {
    const buf = new ArrayBuffer(7);
    const dv = new DataView(buf);
    dv.setUint8(0, C2S_KEY);
    dv.setUint8(1, action);
    dv.setInt32(2, keycode, false);
    dv.setUint8(6, meta);
    wsSendBinary(buf);
  }

  function sendQuickAction(actionId) {
    const buf = new Uint8Array([C2S_ACTION, actionId]);
    wsSendBinary(buf.buffer);
  }

  function sendTextUtf8(text, paste = true) {
    const enc = new TextEncoder().encode(text);
    const out = new Uint8Array(2 + enc.length);
    out[0] = C2S_TEXT;
    out[1] = paste ? 1 : 0;
    out.set(enc, 2);
    wsSendBinary(out.buffer);
  }

  function sendQualityPreset(presetId) {
    const buf = new Uint8Array([C2S_QUALITY, presetId]);
    wsSendBinary(buf.buffer);
  }

  function spawnRipple(relX, relY) {
    const el = document.createElement('div');
    el.className = 'touch-ripple';
    el.style.left = `${relX * 100}%`;
    el.style.top = `${relY * 100}%`;
    canvasOverlay.appendChild(el);
    setTimeout(() => el.remove(), 310);
  }

  canvas.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 && e.pointerType === 'mouse') return;
    canvas.focus({ preventScroll: true });
    const pt = toNormCoords(e.clientX, e.clientY);

    // Nếu đang ở chế độ chọn tọa độ Auto-Click
    if (pickingAutoTarget) {
      pickingAutoTarget = false;
      setAutoClickTarget(pt.xNorm, pt.yNorm, pt.relX, pt.relY);
      openModal('autoClickModal');
      showToast('Đã khóa tọa độ Auto-Click!');
      return;
    }

    pointerDown = true;
    pinchMode = e.ctrlKey;
    canvas.setPointerCapture(e.pointerId);
    spawnRipple(pt.relX, pt.relY);

    sendTouch(TOUCH_DOWN, 1, pt.xNorm, pt.yNorm, 0xffff);
    if (pinchMode) {
      sendTouch(TOUCH_PTR_DOWN, 2, 65535 - pt.xNorm, 65535 - pt.yNorm, 0xffff);
    }
  });

  canvas.addEventListener('pointermove', (e) => {
    if (!pointerDown) return;
    const pt = toNormCoords(e.clientX, e.clientY);
    const now = performance.now();
    if (now - lastMoveSentAt >= 12) {
      flushPointerMove(pt);
    } else {
      queuedMove = pt;
      requestAnimationFrame(() => {
        if (queuedMove && pointerDown) {
          const m = queuedMove;
          queuedMove = null;
          flushPointerMove(m);
        }
      });
    }
  });

  function flushPointerMove(pt) {
    lastMoveSentAt = performance.now();
    sendTouch(TOUCH_MOVE, 1, pt.xNorm, pt.yNorm, 0xffff);
    if (pinchMode) {
      sendTouch(TOUCH_MOVE, 2, 65535 - pt.xNorm, 65535 - pt.yNorm, 0xffff);
    }
  }

  function releasePointer(e) {
    if (!pointerDown) return;
    pointerDown = false;
    queuedMove = null;
    const pt = toNormCoords(e.clientX, e.clientY);
    if (pinchMode) {
      sendTouch(TOUCH_PTR_UP, 2, 65535 - pt.xNorm, 65535 - pt.yNorm, 0);
    }
    sendTouch(TOUCH_UP, 1, pt.xNorm, pt.yNorm, 0);
    pinchMode = false;
  }

  canvas.addEventListener('pointerup', releasePointer);
  canvas.addEventListener('pointercancel', releasePointer);

  // Cuộn chuột mượt mà (TikTok, Facebook, Chrome)
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const pt = toNormCoords(e.clientX, e.clientY);
    const vScroll = -Math.sign(e.deltaY) * Math.min(8, Math.max(1.5, Math.abs(e.deltaY) / 40));
    const hScroll = -Math.sign(e.deltaX) * Math.min(8, Math.abs(e.deltaX) / 40);
    sendScroll(pt.xNorm, pt.yNorm, hScroll, vScroll);
  }, { passive: false });

  // Gõ bàn phím máy tính trực tiếp vào Android khi focus màn hình điện thoại
  const SPECIAL_KEYS = {
    Backspace: 67,
    Enter: 66,
    Tab: 61,
    Escape: 4, // Back
    ArrowUp: 19,
    ArrowDown: 20,
    ArrowLeft: 21,
    ArrowRight: 22,
    Delete: 112,
    Home: 3
  };

  canvas.addEventListener('keydown', (e) => {
    if (e.ctrlKey && e.key.toLowerCase() === 'v') {
      if (navigator.clipboard && navigator.clipboard.readText) {
        navigator.clipboard.readText().then((txt) => {
          if (txt) {
            sendTextUtf8(txt, true);
            showToast('Đã dán văn bản từ máy tính');
          }
        }).catch(() => {});
      }
      return;
    }
    if (SPECIAL_KEYS[e.key] !== undefined) {
      e.preventDefault();
      sendKey(SPECIAL_KEYS[e.key], 2, 0);
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) {
      e.preventDefault();
      sendTextUtf8(e.key, true);
    }
  });

  // =========================================================================
  // UI ACTIONS, MODALS, AUTO-CLICKER, APK & SHELL
  // =========================================================================
  document.querySelectorAll('[data-action]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const id = Number(btn.getAttribute('data-action'));
      sendQuickAction(id);
      if (id === 11) showToast('Đang nạp lại khung hình chính (IDR)...');
      closeAllModals();
    });
  });

  document.querySelectorAll('[data-app]').forEach((btn) => {
    btn.addEventListener('click', () => {
      const app = btn.getAttribute('data-app');
      if (ws && ws.readyState === WebSocket.OPEN) {
        ws.send(JSON.stringify({ type: 'launch_app', app }));
      } else {
        fetch(`/api/launch?app=${encodeURIComponent(app)}`).catch(() => {});
      }
      showToast(`Đang mở ${btn.textContent.trim()}...`);
    });
  });

  qualitySelect.addEventListener('change', () => {
    const id = Number(qualitySelect.value);
    syncQualityChips(id);
    sendQualityPreset(id);
    showToast(`Đang chuyển sang: ${qualitySelect.options[qualitySelect.selectedIndex].text}`);
  });

  document.querySelectorAll('.sq-chip').forEach((chip) => {
    chip.addEventListener('click', () => {
      const id = Number(chip.getAttribute('data-preset'));
      qualitySelect.value = String(id);
      syncQualityChips(id);
      sendQualityPreset(id);
      showToast(`Chế độ hình ảnh: ${chip.textContent.trim()}`);
      closeAllModals();
    });
  });

  function toggleDisplayFit() {
    applyDisplayFit(displayFit === 'fill' ? 'contain' : 'fill');
    showToast(displayFit === 'fill' ? 'Hiển thị: Tràn viền toàn màn hình' : 'Hiển thị: Vừa khít đúng tỷ lệ máy');
  }

  document.getElementById('btnToggleFit')?.addEventListener('click', toggleDisplayFit);
  mFitBtn?.addEventListener('click', toggleDisplayFit);
  document.getElementById('qToggleFit')?.addEventListener('click', () => {
    toggleDisplayFit();
    closeAllModals();
  });
  document.getElementById('qScreenshot')?.addEventListener('click', () => {
    closeAllModals();
    document.getElementById('btnScreenshot')?.click();
  });

  document.getElementById('btnToggleSidebar').addEventListener('click', () => {
    appEl.classList.toggle('sidebar-collapsed');
  });

  document.getElementById('btnToggleBezel').addEventListener('click', () => {
    phoneFrame.classList.toggle('with-bezel');
  });

  document.getElementById('btnFullscreen').addEventListener('click', toggleImmersive);
  document.getElementById('qExitFull')?.addEventListener('click', () => {
    closeAllModals();
    exitImmersive();
  });

  // IP REGION, VMESS XRAY & PROXY MODAL
  const ipInfoReadout = document.getElementById('ipInfoReadout');
  const proxyInput = document.getElementById('proxyInput');
  const vmessInput = document.getElementById('vmessInput');

  async function refreshIpInfo() {
    ipInfoReadout.textContent = 'Đang kiểm tra IP hiện tại...';
    try {
      const resp = await fetch('/api/ip');
      const d = await resp.json();
      const loc = [d.country, d.city].filter(Boolean).join(' · ');
      const tag = d.xray_active ? ` [VMess: ${d.vmess_title || 'ON'}]` : '';
      ipInfoReadout.textContent = `${d.ip || '?'} (${loc || 'Unknown'})${tag}`;
      if (d.android_proxy) proxyInput.value = d.android_proxy;
    } catch (_) {
      ipInfoReadout.textContent = 'Không lấy được IP';
    }
  }

  function openProxyModal() {
    openModal('proxyModal');
    refreshIpInfo();
  }

  document.getElementById('qOpenProxy')?.addEventListener('click', openProxyModal);
  document.getElementById('btnOpenProxyDock')?.addEventListener('click', openProxyModal);
  document.getElementById('btnApplyVmess')?.addEventListener('click', async () => {
    const cfg = vmessInput?.value.trim();
    if (!cfg) {
      showToast('Vui lòng dán JSON VMess hoặc link vmess://');
      return;
    }
    const btn = document.getElementById('btnApplyVmess');
    btn.disabled = true;
    btn.textContent = 'Đang kết nối Xray...';
    showToast('Đang khởi động Xray VMess & đổi IP Android...');
    try {
      const resp = await fetch('/api/vmess', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ config: cfg })
      });
      const d = await resp.json();
      showToast(d.success ? d.message : `Lỗi VMess: ${d.error}`);
      if (d.success) await refreshIpInfo();
    } catch (err) {
      showToast(`Lỗi kết nối: ${err.message}`);
    } finally {
      btn.disabled = false;
      btn.textContent = 'Kết Nối IP (VMess)';
    }
  });

  document.getElementById('btnStopVmess')?.addEventListener('click', async () => {
    await fetch('/api/vmess', { method: 'DELETE' });
    showToast('Đã tắt VMess & về IP gốc');
    refreshIpInfo();
  });

  document.getElementById('btnApplyProxy')?.addEventListener('click', async () => {
    const proxy = proxyInput.value.trim();
    const resp = await fetch('/api/proxy', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ proxy })
    });
    const d = await resp.json();
    showToast(d.success ? d.message : `Lỗi: ${d.error}`);
    refreshIpInfo();
  });
  document.getElementById('btnClearProxy')?.addEventListener('click', async () => {
    proxyInput.value = '';
    const resp = await fetch('/api/proxy', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ proxy: '' })
    });
    const d = await resp.json();
    showToast(d.success ? d.message : `Lỗi: ${d.error}`);
    refreshIpInfo();
  });

  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';

  function toggleImmersive() {
    if (appEl.classList.contains('immersive')) {
      exitImmersive();
    } else {
      appEl.classList.add('immersive');
      document.documentElement.requestFullscreen?.().catch(() => {});
      showToast('Chế độ Toàn màn hình UGPhone — bấm bóng nổi để mở công cụ');
    }
  }

  function exitImmersive() {
    appEl.classList.remove('immersive');
    if (document.fullscreenElement) {
      document.exitFullscreen?.().catch(() => {});
    }
  }

  document.addEventListener('fullscreenchange', () => {
    if (!document.fullscreenElement) {
      appEl.classList.remove('immersive');
    }
  });

  document.getElementById('btnCardResetVideo').addEventListener('click', () => {
    sendQuickAction(11);
    showToast('Đã yêu cầu khung hình IDR mới');
  });

  document.getElementById('btnCardReconnect').addEventListener('click', () => {
    if (ws) ws.close();
    connectWs();
    showToast('Đang kết nối lại luồng Rust...');
  });

  // Modals helper
  function openModal(id) {
    closeAllModals();
    modalBackdrop.classList.add('show');
    document.getElementById(id).classList.add('show');
  }

  function closeAllModals() {
    modalBackdrop.classList.remove('show');
    document.querySelectorAll('.ug-modal.show').forEach((m) => m.classList.remove('show'));
  }

  modalBackdrop.addEventListener('click', closeAllModals);
  document.querySelectorAll('[data-close]').forEach((btn) => {
    btn.addEventListener('click', closeAllModals);
  });

  // Vietnamese Text & Clipboard Modal
  const vnTextInput = document.getElementById('vnTextInput');
  document.getElementById('btnOpenText').addEventListener('click', () => {
    openModal('textModal');
    setTimeout(() => vnTextInput.focus(), 60);
  });
  document.getElementById('qOpenText').addEventListener('click', () => {
    openModal('textModal');
    setTimeout(() => vnTextInput.focus(), 60);
  });

  document.getElementById('btnSendPaste').addEventListener('click', () => {
    const txt = vnTextInput.value;
    if (!txt) return;
    sendTextUtf8(txt, true);
    vnTextInput.value = '';
    closeAllModals();
    showToast('Đã dán văn bản tiếng Việt lên điện thoại!');
  });

  document.getElementById('btnCopyOnly').addEventListener('click', () => {
    const txt = vnTextInput.value;
    if (!txt) return;
    sendTextUtf8(txt, false);
    closeAllModals();
    showToast('Đã chép vào Clipboard điện thoại');
  });

  // HD PNG Screenshot
  document.getElementById('btnScreenshot').addEventListener('click', async () => {
    showToast('Đang xuất ảnh màn hình HD...');
    try {
      const resp = await fetch('/api/screenshot?hd=1');
      if (!resp.ok) throw new Error('Không thể chụp');
      const blob = await resp.blob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `ugpixel_${Date.now()}.png`;
      a.click();
      URL.revokeObjectURL(url);
      showToast('Đã tải ảnh màn hình HD!');
    } catch (err) {
      showToast(`Lỗi chụp màn hình: ${err.message}`);
    }
  });

  // APK Center (File Upload + URL Install + Drag & Drop)
  const apkFileInput = document.getElementById('apkFileInput');
  const apkProgress = document.getElementById('apkProgress');
  const apkProgressBar = document.getElementById('apkProgressBar');
  const apkProgressText = document.getElementById('apkProgressText');

  document.getElementById('btnOpenApk').addEventListener('click', () => openModal('apkModal'));
  document.getElementById('qOpenApk').addEventListener('click', () => openModal('apkModal'));
  document.getElementById('btnPickApk').addEventListener('click', () => apkFileInput.click());
  apkFileInput.addEventListener('change', () => {
    if (apkFileInput.files[0]) uploadApk(apkFileInput.files[0]);
    apkFileInput.value = '';
  });

  document.getElementById('btnInstallApkUrl').addEventListener('click', async () => {
    const url = document.getElementById('apkUrlInput').value.trim();
    if (!url) return;
    apkProgress.hidden = false;
    apkProgressBar.style.width = '50%';
    apkProgressText.textContent = 'Đang tải & cài APK từ URL...';
    try {
      const resp = await fetch('/api/install-url', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ url })
      });
      const data = await resp.json();
      apkProgressBar.style.width = '100%';
      apkProgressText.textContent = data.success ? data.message : data.error;
      showToast(data.success ? 'Cài đặt APK thành công!' : `Lỗi: ${data.error}`);
    } catch (err) {
      apkProgressText.textContent = err.message;
    }
  });

  function uploadApk(file) {
    if (!file.name.toLowerCase().endsWith('.apk')) {
      showToast('Vui lòng chọn file .apk hợp lệ');
      return;
    }
    openModal('apkModal');
    apkProgress.hidden = false;
    apkProgressBar.style.width = '0%';
    apkProgressText.textContent = `Đang tải lên ${file.name}...`;

    const xhr = new XMLHttpRequest();
    xhr.open('POST', '/api/upload');
    xhr.upload.onprogress = (ev) => {
      if (ev.lengthComputable) {
        const pct = Math.round((ev.loaded / ev.total) * 85);
        apkProgressBar.style.width = `${pct}%`;
        apkProgressText.textContent = `Đang tải lên ${file.name} (${pct}%)...`;
      }
    };
    xhr.onload = () => {
      try {
        const data = JSON.parse(xhr.responseText);
        apkProgressBar.style.width = '100%';
        apkProgressText.textContent = data.success ? data.message : data.error;
        showToast(data.success ? `Đã cài ${file.name}!` : `Lỗi cài: ${data.error}`);
      } catch (_) {
        apkProgressText.textContent = 'Phản hồi không hợp lệ từ máy chủ';
      }
    };
    xhr.onerror = () => {
      apkProgressText.textContent = 'Lỗi kết nối khi tải lên APK';
    };
    const fd = new FormData();
    fd.append('apk', file);
    xhr.send(fd);
  }

  window.addEventListener('dragover', (e) => {
    e.preventDefault();
    dropOverlay.classList.add('show');
  });
  window.addEventListener('dragleave', (e) => {
    if (!e.relatedTarget) dropOverlay.classList.remove('show');
  });
  window.addEventListener('drop', (e) => {
    e.preventDefault();
    dropOverlay.classList.remove('show');
    if (e.dataTransfer?.files?.length) {
      uploadApk(e.dataTransfer.files[0]);
    }
  });

  // =========================================================================
  // UGPHONE AUTO-CLICKER AFK
  // =========================================================================
  let autoTarget = null;
  let autoTimer = null;
  const autoMarker = document.getElementById('autoClickMarker');
  const autoCoordReadout = document.getElementById('autoCoordReadout');
  const btnToggleAuto = document.getElementById('btnToggleAutoClick');
  const dockAutoBtn = document.getElementById('btnOpenAutoClick');

  document.getElementById('btnOpenAutoClick').addEventListener('click', () => openModal('autoClickModal'));
  document.getElementById('qOpenAuto').addEventListener('click', () => openModal('autoClickModal'));

  document.getElementById('btnPickTarget').addEventListener('click', () => {
    pickingAutoTarget = true;
    closeAllModals();
    showToast('Hãy bấm vào vị trí cần Auto-Click trên màn hình điện thoại');
  });

  function setAutoClickTarget(xNorm, yNorm, relX, relY) {
    autoTarget = { xNorm, yNorm, relX, relY };
    autoCoordReadout.textContent = `${Math.round(relX * 100)}%, ${Math.round(relY * 100)}%`;
    autoMarker.style.left = `${relX * 100}%`;
    autoMarker.style.top = `${relY * 100}%`;
    autoMarker.hidden = false;
  }

  btnToggleAuto.addEventListener('click', () => {
    if (autoTimer) {
      stopAutoClicker();
      return;
    }
    if (!autoTarget) {
      showToast('Hãy chọn điểm chạm trên màn hình trước!');
      return;
    }
    const ms = Math.max(100, Number(document.getElementById('autoIntervalInput').value) || 1000);
    autoTimer = setInterval(() => {
      if (!autoTarget) return;
      sendTouch(TOUCH_DOWN, 9, autoTarget.xNorm, autoTarget.yNorm, 0xffff);
      setTimeout(() => {
        if (autoTarget) sendTouch(TOUCH_UP, 9, autoTarget.xNorm, autoTarget.yNorm, 0);
      }, 30);
      spawnRipple(autoTarget.relX, autoTarget.relY);
    }, ms);
    btnToggleAuto.textContent = 'Dừng Auto-Click';
    dockAutoBtn.classList.add('active');
    closeAllModals();
    showToast(`Đã bật Auto-Click mỗi ${ms}ms!`);
  });

  function stopAutoClicker() {
    if (autoTimer) {
      clearInterval(autoTimer);
      autoTimer = null;
    }
    btnToggleAuto.textContent = 'Bắt Đầu Auto';
    dockAutoBtn.classList.remove('active');
    showToast('Đã dừng Auto-Click');
  }

  // =========================================================================
  // ADB SHELL CONSOLE
  // =========================================================================
  const shellOutput = document.getElementById('shellOutput');
  const shellInput = document.getElementById('shellInput');

  document.getElementById('btnOpenShell').addEventListener('click', () => {
    openModal('shellModal');
    setTimeout(() => shellInput.focus(), 60);
  });

  async function runShell() {
    const cmd = shellInput.value.trim();
    if (!cmd) return;
    shellInput.value = '';
    shellOutput.textContent += `\n$ ${cmd}\n`;
    shellOutput.scrollTop = shellOutput.scrollHeight;
    try {
      const resp = await fetch('/api/shell', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ command: cmd })
      });
      const data = await resp.json();
      if (data.stdout) shellOutput.textContent += `${data.stdout}\n`;
      if (data.stderr) shellOutput.textContent += `[ERR] ${data.stderr}\n`;
    } catch (err) {
      shellOutput.textContent += `[NET ERR] ${err.message}\n`;
    }
    shellOutput.scrollTop = shellOutput.scrollHeight;
  }

  document.getElementById('btnRunShell').addEventListener('click', runShell);
  shellInput.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') runShell();
  });

  // =========================================================================
  // CLOUD PHONE BACKUP & RESTORE MANAGER
  // =========================================================================
  const backupListEl = document.getElementById('backupList');
  const backupNoteInput = document.getElementById('backupNoteInput');
  const backupUploadInput = document.getElementById('backupUploadInput');

  function openBackupManager() {
    openModal('backupModal');
    loadBackups();
  }

  document.getElementById('btnOpenBackup').addEventListener('click', openBackupManager);
  document.getElementById('qOpenBackup').addEventListener('click', openBackupManager);
  document.getElementById('btnRefreshBackups').addEventListener('click', loadBackups);

  async function loadBackups() {
    backupListEl.innerHTML = '<div class="backup-empty">Đang tải danh sách sao lưu...</div>';
    try {
      const resp = await fetch('/api/backups');
      const data = await resp.json();
      const list = data.backups || [];
      if (!list.length) {
        backupListEl.innerHTML = '<div class="backup-empty">Chưa có bản sao lưu nào. Bấm "Sao Lưu Ngay" để lưu dữ liệu máy!</div>';
        return;
      }
      backupListEl.innerHTML = '';
      list.forEach((b) => {
        const sizeStr = b.size_bytes >= 1048576
          ? `${(b.size_bytes / 1048576).toFixed(1)} MB`
          : `${Math.max(1, Math.round(b.size_bytes / 1024))} KB`;
        const dateStr = b.created_at_unix
          ? new Date(b.created_at_unix * 1000).toLocaleString('vi-VN')
          : '--';
        const badges = [
          sizeStr,
          `${b.apk_count} APK`,
          b.has_appdata ? 'Dữ liệu App' : null,
          b.cloud_synced ? '☁️ Cloud' : null,
          dateStr
        ].filter(Boolean).join(' · ');
        const row = document.createElement('div');
        row.className = 'backup-item';
        row.innerHTML = `
          <div class="backup-info">
            <div class="backup-name">${escapeHtml(b.note || b.filename)}</div>
            <div class="backup-meta mono">${badges}</div>
          </div>
          <div class="backup-actions">
            <button class="b-restore" data-restore="${escapeHtml(b.filename)}">Khôi phục</button>
            <a href="/api/backups/download/${encodeURIComponent(b.filename)}" download>Tải về</a>
            <button class="b-del" data-del="${escapeHtml(b.filename)}">Xóa</button>
          </div>
        `;
        backupListEl.appendChild(row);
      });

      backupListEl.querySelectorAll('[data-restore]').forEach((btn) => {
        btn.addEventListener('click', async () => {
          const fname = btn.getAttribute('data-restore');
          btn.disabled = true;
          btn.textContent = 'Đang khôi phục...';
          showToast(`Đang khôi phục APK & dữ liệu đăng nhập từ ${fname}...`);
          try {
            const resp = await fetch('/api/backups/restore', {
              method: 'POST',
              headers: { 'Content-Type': 'application/json' },
              body: JSON.stringify({ filename: fname })
            });
            const data = await resp.json();
            showToast(data.success ? data.message : `Lỗi: ${data.error}`);
          } catch (err) {
            showToast(`Lỗi kết nối: ${err.message}`);
          } finally {
            btn.disabled = false;
            btn.textContent = 'Khôi phục';
          }
        });
      });

      backupListEl.querySelectorAll('[data-del]').forEach((btn) => {
        btn.addEventListener('click', async () => {
          const fname = btn.getAttribute('data-del');
          await fetch(`/api/backups/${encodeURIComponent(fname)}`, { method: 'DELETE' });
          showToast(`Đã xóa ${fname}`);
          loadBackups();
        });
      });
    } catch (err) {
      backupListEl.innerHTML = `<div class="backup-empty">Lỗi tải danh sách: ${escapeHtml(err.message)}</div>`;
    }
  }

  document.getElementById('btnCreateBackup').addEventListener('click', async () => {
    const btn = document.getElementById('btnCreateBackup');
    btn.disabled = true;
    btn.textContent = 'Đang sao lưu...';
    showToast('Đang sao lưu dữ liệu đăng nhập App, APK, /sdcard & đồng bộ Cloud...');
    try {
      const resp = await fetch('/api/backups/create', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ note: backupNoteInput.value.trim() })
      });
      const data = await resp.json();
      if (data.success) {
        backupNoteInput.value = '';
        showToast(data.message);
        loadBackups();
      } else {
        showToast(`Lỗi sao lưu: ${data.error}`);
      }
    } catch (err) {
      showToast(`Lỗi kết nối: ${err.message}`);
    } finally {
      btn.disabled = false;
      btn.textContent = 'Sao Lưu Ngay';
    }
  });

  document.getElementById('btnUploadBackup').addEventListener('click', () => backupUploadInput.click());
  backupUploadInput.addEventListener('change', async () => {
    const file = backupUploadInput.files[0];
    backupUploadInput.value = '';
    if (!file) return;
    showToast(`Đang tải lên ${file.name}...`);
    const fd = new FormData();
    fd.append('backup', file);
    try {
      const resp = await fetch('/api/backups/upload', { method: 'POST', body: fd });
      const data = await resp.json();
      showToast(data.success ? data.message : `Lỗi: ${data.error}`);
      loadBackups();
    } catch (err) {
      showToast(`Lỗi tải lên: ${err.message}`);
    }
  });

  function escapeHtml(s) {
    return String(s)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  // =========================================================================
  // MAGNETIC FLOATING BUBBLE (FULLSCREEN / MOBILE)
  // =========================================================================
  const bubble = document.getElementById('ugBubble');
  let bDrag = false;
  let bMoved = false;
  let bStartX = 0, bStartY = 0, bInitLeft = 0, bInitTop = 0;

  bubble.addEventListener('pointerdown', (e) => {
    bDrag = true;
    bMoved = false;
    bStartX = e.clientX;
    bStartY = e.clientY;
    const r = bubble.getBoundingClientRect();
    bInitLeft = r.left;
    bInitTop = r.top;
    bubble.setPointerCapture(e.pointerId);
  });

  bubble.addEventListener('pointermove', (e) => {
    if (!bDrag) return;
    const dx = e.clientX - bStartX;
    const dy = e.clientY - bStartY;
    if (Math.hypot(dx, dy) > 6) {
      bMoved = true;
      bubble.style.right = 'auto';
      bubble.style.left = `${Math.max(8, Math.min(window.innerWidth - 54, bInitLeft + dx))}px`;
      bubble.style.top = `${Math.max(8, Math.min(window.innerHeight - 54, bInitTop + dy))}px`;
    }
  });

  document.getElementById('mobileHud')?.addEventListener('click', () => {
    openModal('quickMenuModal');
  });

  bubble.addEventListener('pointerup', () => {
    if (!bDrag) return;
    bDrag = false;
    if (!bMoved) {
      openModal('quickMenuModal');
    } else {
      const curLeft = parseFloat(bubble.style.left) || 0;
      bubble.style.transition = 'left 0.22s ease';
      bubble.style.left = curLeft < window.innerWidth / 2 ? '6px' : `${window.innerWidth - 40}px`;
      setTimeout(() => { bubble.style.transition = ''; }, 240);
    }
  });

  // =========================================================================
  // TOAST HELPER & BOOTSTRAP
  // =========================================================================
  let toastTimer = null;
  function showToast(msg) {
    toastEl.textContent = msg;
    toastEl.classList.add('show');
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toastEl.classList.remove('show'), 2300);
  }

  connectWs();
})();
