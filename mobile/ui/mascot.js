// The mascot, same as on the PC (desktop/src/app/mascot.rs): the face comes from the 4 × 4
// expression sheet and the body sways in thin strips, nonstop. All with files of the app itself.
'use strict';
var Mascot = (function () {
  var TAU = Math.PI * 2, ENTRANCE = 1.1, FEET = 247 / 256, BODY_HEIGHT = 221 / 256, MIDDLE = 135 / 256;
  var CIGAR = [0.97, 0.215], STRIPS = 128;
  var images = {};

  function image(name) {
    if (!images[name]) {
      images[name] = new Image();
      images[name].src = 'img/' + name + '.webp';
    }
    return images[name];
  }

  function pose(mood, t) {
    function wave(period, phase) { return Math.sin((t / period + phase) * TAU); }
    var p, step;
    if (mood === 'sad') {
      p = { i: 0.022 * wave(5.2, 0), e: 0.985 + 0.02 * wave(3.6, 0), s: 0 };
    } else if (mood === 'grumpy') {
      var c = Math.max(t - ENTRANCE, 0) % 5.5;
      var shake = c >= 2.6 && c < 3.9 ? Math.sin((c - 2.6) / 1.3 * Math.PI) * Math.sin((c - 2.6) / 0.43 * TAU) : 0;
      p = { i: 0.012 * wave(4.4, 0) + 0.075 * shake, e: 1 + 0.016 * wave(1.9, 0), s: 0 };
    } else if (mood === 'happy') {
      step = wave(1.3, 0);
      p = { i: 0.085 * step, e: 0.985 + 0.045 * step * step, s: 0.035 * step * step };
    } else {
      p = { i: 0.04 * wave(3.8, 0), e: 1 + 0.018 * wave(1.9, 0.2), s: 0 };
    }
    var JUMP = 0.5, settle = Math.min(Math.max((t - JUMP) / (ENTRANCE - JUMP), 0), 1);
    p.i *= settle;
    p.s *= settle;
    p.e = 1 + (p.e - 1) * settle;
    if (t < JUMP) {
      var k = t / JUMP;
      p.s = k < 0.62 ? -1.1 + 1.3 * (1 - Math.pow(1 - k / 0.62, 2)) : 0.2 * (1 - Math.pow((k - 0.62) / 0.38, 2));
      p.e = 1 + 0.16 * Math.sin(k * Math.PI);
    } else {
      var m = t - JUMP;
      p.e -= 0.3 * Math.exp(-6.5 * m) * Math.sin(13 * m);
    }
    return p;
  }

  function spring(t) {
    t -= 0.3;
    return t <= 0 ? 0 : 1 - Math.exp(-9 * t) * Math.cos(12 * t);
  }

  function frameAt(scenes, t) {
    var total = 0, i;
    for (i = 0; i < scenes.length; i++) total += scenes[i][1];
    t = Math.max(t, 0) % total;
    for (i = 0; i < scenes.length; i++) {
      if (t < scenes[i][1]) return scenes[i][0];
      t -= scenes[i][1];
    }
    return 0;
  }

  // One mascot on a canvas. `show(mood, scenes)` changes the mood and replays the entrance.
  function create(canvas) {
    var ctx = canvas.getContext('2d'), self = { mood: null, scenes: [[0, 1]], moving: true };
    var startedAt = null, frameId = 0, running = false;

    function draw(t) {
      var W = canvas.clientWidth, H = canvas.clientHeight, dpr = Math.min(window.devicePixelRatio || 1, 3);
      if (!W || !H) return;
      if (canvas.width !== Math.round(W * dpr)) { canvas.width = Math.round(W * dpr); canvas.height = Math.round(H * dpr); }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, W, H);
      var mood = self.mood, face = image('face-' + mood), money = image('money');
      var h = H * (mood === 'rich' ? 0.70 : 0.76);
      var px = W / 2 - h * (mood === 'happy' ? 0.1 : 0), py = H - h * 0.09;
      var p = pose(mood, t);

      function ornament(n, width, x, y) {
        var k = spring(t), l = width * h * k, half = money.width / 2;
        if (l > 0) ctx.drawImage(money, (n % 2) * half, (n >> 1) * half, half, half, px + x * h - l / 2, py + y * h - l, l, l);
      }

      if (mood === 'rich') { ornament(2, 1.0, -0.42, -0.02); ornament(2, 1.0, 0.50, -0.02); }
      var near = Math.min(Math.max(1 - Math.abs(p.s) * 2.2, 0), 1), r = 0.6 + 0.4 * near;
      ctx.fillStyle = 'rgba(0,0,0,' + 0.15 * near + ')';
      ctx.beginPath();
      ctx.ellipse(px + 0.02 * h, py + 0.01 * h, 0.36 * h * r, 0.045 * h * r, 0, 0, TAU);
      ctx.fill();

      var lean = [], i;
      for (i = 0; i <= 25; i++) lean.push(pose(mood, Math.max(t - Math.min(i, 24) / 24 * 0.13, 0)).i);
      var unit = h / BODY_HEIGHT;
      function point(x, y) {
        var u = (x - MIDDLE) * unit, v = (y - (1 - FEET)) * unit, rise = Math.max(v / h, 0), a = Math.min(rise * 24, 24), b = Math.floor(a);
        var inc = lean[b] * (1 - (a - b)) + lean[b + 1] * (a - b);
        return [px + u / Math.sqrt(p.e) + inc * Math.pow(rise, 1.2) * h, py - v * p.e - p.s * h];
      }
      ctx.save();
      if (p.s < 0) { ctx.beginPath(); ctx.rect(0, 0, W, py + 0.03 * h); ctx.clip(); }
      var n = frameAt(self.scenes, t - ENTRANCE), side = face.width / 4, sx = (n % 4) * side, sy = (n >> 2) * side, step = side / STRIPS;
      for (i = 0; i < STRIPS; i++) {
        var upper = point(0, 1 - i / STRIPS), lower = point(0, 1 - (i + 1) / STRIPS);
        // a little taller than its place, so no gap opens between the strips
        ctx.drawImage(face, sx + 0.5, sy + i * step, side - 1, Math.min(step * 1.5, side - i * step), (upper[0] + lower[0]) / 2, upper[1], unit / Math.sqrt(p.e), (lower[1] - upper[1]) * 1.5);
      }
      ctx.restore();

      if (mood === 'sad') ornament(0, 0.34, 0.40, 0.12);
      if (mood === 'happy') ornament(1, 0.52, 0.55, 0.10);
      if (mood === 'rich') {
        ornament(3, 0.50, -0.56, 0.10);
        ornament(1, 0.32, 0.72, 0.10);
        smoke(point(CIGAR[0], CIGAR[1]), h, t);
      }
    }

    function smoke(tip, h, t) {
      var strength = Math.min(Math.max((t - ENTRANCE) / 0.8, 0), 1), N = 28;
      function em(i) {
        var k = i / N;
        return [tip[0] + (Math.sin(k * 9 - t * 2.4) * 0.05 * Math.sqrt(k) + 0.05 * k) * h, tip[1] - 0.62 * k * h];
      }
      for (var i = 0; i < N; i++) {
        var k = i / N, a = em(i), b = em(i + 1);
        ctx.strokeStyle = 'rgba(244,241,248,' + strength * 0.95 * (1 - k) * Math.min(k * 8, 1) + ')';
        ctx.lineWidth = h * (0.022 + 0.03 * k);
        ctx.beginPath(); ctx.moveTo(a[0], a[1]); ctx.lineTo(b[0], b[1]); ctx.stroke();
      }
    }

    function step(now) {
      frameId = 0;
      if (!running || !canvas.isConnected) return;
      var ready = image('face-' + self.mood).complete && image('money').complete;
      if (ready) {
        if (startedAt === null) startedAt = now;
        // without animations, it stands still already in place
        draw(self.moving ? (now - startedAt) / 1000 : ENTRANCE + 1);
      }
      if (!ready || self.moving) frameId = requestAnimationFrame(step);
    }

    self.show = function (mood, scenes, moving) {
      if (mood !== self.mood) startedAt = null;
      self.mood = mood; self.scenes = scenes; self.moving = moving;
      self.setRunning(true);
    };
    // Stopped while it is not showing, so no battery is wasted.
    self.setRunning = function (on) {
      running = on;
      if (on && !frameId) frameId = requestAnimationFrame(step);
      if (!on && frameId) { cancelAnimationFrame(frameId); frameId = 0; }
    };
    self.restart = function () { startedAt = null; };
    return self;
  }

  return { create: create, pose: pose };
})();
