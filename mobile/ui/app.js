// The phone screens. No libraries and no internet: the math and the rules live in the
// Rust core, which answers `request`.
'use strict';

// ------------------------------------------------------------------ talking to the core

function request(cmd, data) {
  var text = JSON.stringify(Object.assign({}, data, { cmd: cmd })), r;
  if (window.Phone) {
    r = window.Phone.call(text);
  } else {
    // preview in the PC browser
    var x = new XMLHttpRequest();
    x.open('POST', '/', false);
    x.setRequestHeader('X-BuckMe', '1');
    x.send(text);
    r = x.responseText;
  }
  r = JSON.parse(r);
  if (r.error) throw new Error(r.error);
  return r.ok;
}

// ------------------------------------------------------------------ language

// Texts and formats of the language in use. The key of each text is the text in English.
var L;
function loadLanguage() { L = request('language'); document.documentElement.lang = L.code; }

function fill(text, values) {
  return text.replace(/\{(\w+)\}/g, function (all, k) { return values && k in values ? values[k] : all; });
}

function t(text, values) { return fill(typeof L.texts[text] === 'string' ? L.texts[text] : text, values); }

// Text that changes with a number: one form, two, or the three of Russian and Ukrainian.
function tn(n, one, many, values) {
  var f = L.texts[one], i = n === 1 ? 0 : 1;
  if (!Array.isArray(f)) f = [one, many];
  if (f.length === 3) i = n % 10 === 1 && n % 100 !== 11 ? 0 : n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 12 || n % 100 > 14) ? 1 : 2;
  return fill(f[Math.min(i, f.length - 1)], Object.assign({ n: n }, values));
}

// ------------------------------------------------------------------ building blocks

function esc(t) {
  return String(t === null || t === undefined ? '' : t).replace(/[&<>"']/g, function (c) { return '&#' + c.charCodeAt(0) + ';'; });
}

function svg(name, cssClass) {
  var d = ICONS[name];
  return '<svg class="' + (cssClass || 'i') + '" viewBox="' + d[0] + '" fill="none"' + (d[2] ? ' stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"' : '') + ' aria-hidden="true">' + d[1] + '</svg>';
}

// The font size follows the length, so the value always fits on one line.
function fitFont(text, max, width) {
  return Math.min(max, Math.floor((width || 300) / (String(text).length * 0.6)));
}

function row(o) {
  var end = o.value !== undefined ? '<span class="value ' + (o.valueTone || '') + '">' + esc(o.value) + '</span>' : '';
  return '<button class="row" data-action="' + o.a + '" data-value="' + esc(o.v || '') + '">' + (o.icon ? '<span class="mini ' + (o.mini || '') + '">' + svg(o.icon) + '</span>' : '') +
    (o.color ? '<span class="dot" style="background:' + esc(o.color) + '"></span>' : '') +
    '<span class="middle"><b class="truncate">' + esc(o.name) + '</b>' + (o.sub ? '<small class="truncate ' + (o.tone || '') + '">' + esc(o.sub) + '</small>' : '') + '</span>' + end + (o.arrow ? svg(o.arrow === true ? 'ChevronRight' : o.arrow) : '') + '</button>';
}

// Button with only an icon; the colored dot says there is something to see there.
function icon(a, v, drawing, name, notice) {
  return '<button class="icon-button" data-action="' + a + '" data-value="' + v + '" data-name="' + esc(name) + '" aria-label="' + esc(name + (notice ? ', ' + notice[1] : '')) + '">' + svg(drawing) + (notice ? '<i class="' + notice[0] + '"></i>' : '') + '</button>';
}

function option(a, icon, text, cssClass, v) {
  return '<button class="option ' + (cssClass || '') + '" data-action="' + a + '" data-value="' + esc(v || '') + '">' + (icon ? svg(icon) : '') + '<span>' + esc(text) + '</span></button>';
}

function tabs(a, list, current) {
  var i = list.map(function (x) { return x[0]; }).indexOf(current);
  return '<div class="tabs"><span class="tabs-track"><span class="thumb" style="width:' + 100 / list.length + '%;transform:translateX(' + i * 100 + '%)' + (i < 0 ? ';visibility:hidden' : '') + '"></span></span>' + list.map(function (x) {
    return '<button data-action="' + a + '" data-value="' + esc(x[0]) + '" class="' + (x[0] === current ? 'on' : '') + '">' + esc(x[1]) + '</button>';
  }).join('') + '</div>';
}

function header(title, side) {
  return '<div class="header"><button class="back" data-action="goBack" aria-label="' + t('Back') + '">' + svg('ChevronLeft') + '</button><h1>' + esc(title) + '</h1>' + (side || '<span class="side"></span>') + '</div>';
}

function accountIcon(c) { return c.kind === 'bank' ? { icon: 'CreditCard', mini: app.card === 'gray' ? 'gray' : '' } : { icon: 'WalletMark', mini: 'hollow' }; }

// ------------------------------------------------------------------ money and dates

// Typed like on a card machine: digits come in through the cents, if the currency has them.
function money(cents) {
  var s = String(L.decimals ? Math.abs(cents) : Math.round(Math.abs(cents) / 100)), end = '';
  if (L.decimals) {
    while (s.length < 3) s = '0' + s;
    end = L.decimal + s.slice(-2);
    s = s.slice(0, -2);
  }
  // '$5', but 'CHF 5'
  var symbol = L.symbol + (L.money.indexOf('{symbol}{amount}') >= 0 && /[a-z]$/i.test(L.symbol) ? ' ' : '');
  return (cents < 0 ? '\u2212 ' : '') + fill(L.money, { symbol: symbol, amount: s.replace(/\B(?=(\d{3})+$)/g, L.group) + end });
}

function parseCents(text) {
  var n = parseInt(text.replace(L.symbol, '').replace(/\D/g, '').replace(/^0+/, '').slice(0, L.decimals ? 13 : 11), 10);
  return isNaN(n) ? 0 : L.decimals ? n : n * 100;
}

function moneyField(id, cents) {
  return '<input class="money-input" id="' + id + '" inputmode="numeric" autocomplete="off" aria-label="' + t('Amount') + '" value="' + esc(money(cents)) + '">';
}

function bindMoney(el, changed) {
  var i = el.querySelector('.money-input');
  if (!i) return;
  function fit() {
    i.style.fontSize = fitFont(i.value, window.innerHeight < 540 ? 36 : 44) + 'px';
    // after the last digit: in some languages the symbol comes at the end
    var end = i.value.search(/\D*$/);
    i.setSelectionRange(end, end);
  }
  i.addEventListener('input', function () {
    var c = parseCents(i.value);
    i.value = money(c);
    fit();
    changed(c);
  });
  i.addEventListener('focus', function () { setTimeout(fit, 0); });
  i.addEventListener('click', fit);
  fit();
}

function longDate(iso) {
  var p = iso.split('-'), f = L.day_month;
  if (p[0] !== app.today.slice(0, 4)) f = L.day_month_year;
  return (iso === app.today ? t('Today') + ', ' : '') + fill(f, { day: +p[2], month: L.months_after_day[p[1] - 1], year: p[0] });
}

function calendar(iso, when) {
  var year = +iso.slice(0, 4), month = +iso.slice(5, 7) - 1;
  function body() {
    var firstDay = (new Date(year, month, 1).getDay() + (L.monday_first ? 6 : 0)) % 7, days = new Date(year, month + 1, 0).getDate(), h = '';
    for (var w = 0; w < 7; w++) h += '<small>' + L.weekdays[(w + (L.monday_first ? 1 : 0)) % 7] + '</small>';
    for (var i = 0; i < firstDay; i++) h += '<i></i>';
    for (var d = 1; d <= days; d++) {
      var x = year + '-' + ('0' + (month + 1)).slice(-2) + '-' + ('0' + d).slice(-2);
      h += '<button data-action="day" data-value="' + x + '" class="' + (x === iso ? 'on ' : '') + (x === app.today ? 'today' : '') + '"><span>' + d + '</span></button>';
    }
    return '<div class="month"><button data-action="month" data-value="-1" aria-label="' + t('Previous month') + '">' + svg('ChevronLeft') + '</button><b>' + fill(L.month_year, { month: L.months[month].charAt(0).toUpperCase() + L.months[month].slice(1), year: year }) + '</b><button data-action="month" data-value="1" aria-label="' + t('Next month') + '">' + svg('ChevronRight') + '</button></div><div class="days">' + h + '</div>';
  }
  var f = sheet(body(), {
    month: function (v) { var d = new Date(year, month + +v, 1); year = d.getFullYear(); month = d.getMonth(); f.replace(body(), +v); },
    day: function (v) { f.close(); when(v); }
  });
}

// ------------------------------------------------------------------ shared state

var app = { card: 'purple', animations: true, theme: 'light', today: '', version: -1, sync: {} };
var stack = [], sheets = [], noticeTimer = 0;

function notify(text, failure) {
  var a = document.getElementById('notice');
  a.textContent = text;
  a.className = 'on' + (failure ? ' failure' : '');
  clearTimeout(noticeTimer);
  noticeTimer = setTimeout(function () { a.className = failure ? 'failure' : ''; }, failure ? 5000 : 3000);
}

// What only Android knows. The texts stay here, where they are translated.
function phoneSays(what, detail) {
  if (what === 'saved') notify(t('File saved.'));
  else if (what === 'export_again') notify(t('Export it again, please.'), true);
  else if (what === 'too_big') notify(t('This file is too big.'), true);
  else if (what === 'file_failed') notify(t('Could not open the file: {error}', { error: detail }), true);
  else if (what === 'no_browser') notify(t('This phone has no browser.'), true);
  else if (what === 'no_files_app') notify(t('This phone has no files app.'), true);
}

function attempt(f) {
  try { return f(); } catch (x) { notify(x.message, true); }
}

// The WebView answers with the theme of the window, not of the phone: Android is who knows.
function phoneIsDark() {
  return window.Phone ? window.Phone.isDark() : window.matchMedia('(prefers-color-scheme: dark)').matches;
}

function applyPreferences(prefs) {
  app.card = prefs.card; app.animations = prefs.animations; app.theme = prefs.theme;
  var dark = prefs.theme === 'dark' || (prefs.theme === 'auto' && phoneIsDark());
  document.documentElement.className = (dark ? 'dark' : '') + (prefs.animations ? '' : ' still');
  if (window.Phone) window.Phone.setBars(dark);
}

// ------------------------------------------------------------------ motion

function animate(el, from, to, ms, curve) {
  if (el && app.animations && el.animate) el.animate([from, to], { duration: ms || 220, easing: curve || 'cubic-bezier(.2,.8,.2,1)' });
}

// The new content comes in from the side the user moved to.
function slideIn(el, side) { animate(el, { transform: 'translateX(' + side * 46 + 'px)', opacity: 0 }, { transform: 'none', opacity: 1 }, 260); }

// Replaces the content without killing the motion: what was on screen starts from where it was.
var ANIMATED = [['.thumb', 'transform'], ['.bar i', 'width'], ['.ring .level', 'strokeDasharray']];
function swapHtml(el, html) {
  function read() {
    return {
      animated: ANIMATED.map(function (a) { return [].map.call(el.querySelectorAll(a[0]), function (x) { return x.style[a[1]]; }); }),
      switches: [].map.call(el.querySelectorAll('.switch'), function (x) { return x.parentNode.classList.contains('on'); }),
      values: [].map.call(el.querySelectorAll('.amount, .big, .cover b'), function (x) { return x.getAttribute('data-target') || x.textContent; }),
      texts: [].map.call(el.querySelectorAll('.stepper b'), function (x) { return x.textContent; })
    };
  }
  var before = el.firstChild && app.animations ? read() : null;
  el.innerHTML = html;
  if (!before) return;
  var now = read(), goBack = [];
  function sameCount(k) { return before[k].length === now[k].length; }
  ANIMATED.forEach(function (a, n) {
    var from = before.animated[n], to = now.animated[n];
    if (from.length !== to.length) return;
    [].forEach.call(el.querySelectorAll(a[0]), function (x, i) {
      if (from[i] === to[i]) return;
      x.style[a[1]] = from[i];
      goBack.push(function () { x.style[a[1]] = to[i]; });
    });
  });
  if (sameCount('switches')) [].forEach.call(el.querySelectorAll('.switch'), function (x, i) {
    if (before.switches[i] === now.switches[i]) return;
    x.parentNode.classList.toggle('on');
    goBack.push(function () { x.parentNode.classList.toggle('on'); });
  });
  if (goBack.length) { el.offsetWidth; goBack.forEach(function (f) { f(); }); }
  if (sameCount('values')) [].forEach.call(el.querySelectorAll('.amount, .big, .cover b'), function (x, i) { countUp(x, before.values[i], now.values[i]); });
  if (sameCount('texts')) [].forEach.call(el.querySelectorAll('.stepper b'), function (x, i) {
    if (before.texts[i] !== now.texts[i]) animate(x, { transform: 'scale(1.45)' }, { transform: 'none' }, 260);
  });
}

// The value runs from one number to the other.
function countUp(el, from, to) {
  function num(t) { return (/^[-\u2212]/.test(t) ? -1 : 1) * parseCents(t); }
  var a = num(from), b = num(to), start = 0;
  if (a === b || !app.animations) return;
  el.setAttribute('data-target', to);
  function step(t) {
    start = start || t;
    var x = Math.min((t - start) / 600, 1), y = 1 - Math.pow(1 - x, 4);
    el.textContent = x < 1 ? money(Math.round(a + (b - a) * y)) : to;
    if (x < 1) requestAnimationFrame(step); else el.removeAttribute('data-target');
  }
  el.textContent = money(a);
  requestAnimationFrame(step);
}

// The new theme opens in a circle from where the user touched.
function swapTheme(run) {
  if (!app.animations || !document.startViewTransition) { run(); return; }
  var x = tap.x, y = tap.y, r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  document.startViewTransition(function () { attempt(run); }).ready.then(function () {
    document.documentElement.animate([{ clipPath: 'circle(0px at ' + x + 'px ' + y + 'px)' }, { clipPath: 'circle(' + r + 'px at ' + x + 'px ' + y + 'px)' }], { duration: 480, easing: 'cubic-bezier(.4,0,.2,1)', pseudoElement: '::view-transition-new(root)' });
  }, function () { });
}

// Every button sinks under the finger and springs back; a ripple starts where it was touched.
var tap = { x: 0, y: 0, el: null, timer: 0 }, busy = false;
function pressDown(el) { tap.el = el; if (el) el.classList.add('pressed'); }
function releaseTap() {
  var el = tap.el;
  clearTimeout(tap.timer);
  tap.el = null;
  // on a quick tap there is still time to see the button go down
  if (el) setTimeout(function () { el.classList.remove('pressed'); }, 90);
}
document.addEventListener('touchstart', function (ev) {
  var b = ev.target.closest ? ev.target.closest('button') : null, t = ev.touches[0];
  releaseTap();
  tap.x = t.clientX; tap.y = t.clientY;
  if (!b || b.disabled) return;
  // waits a moment: it may just be the page scrolling
  tap.timer = setTimeout(function () { pressDown(b); }, 50);
}, { passive: true });
document.addEventListener('touchmove', function (ev) {
  var t = ev.touches[0];
  if (Math.abs(t.clientX - tap.x) + Math.abs(t.clientY - tap.y) > 12) releaseTap();
}, { passive: true });
document.addEventListener('touchend', releaseTap, { passive: true });
document.addEventListener('touchcancel', releaseTap, { passive: true });

function ripple(b, ev) {
  if (!app.animations) return;
  if (!b.classList.contains('pressed')) { pressDown(b); releaseTap(); }
  if (!/\b(row|option|icon-button|item|ring|card|savings)\b/.test(b.className)) return;
  var r = b.getBoundingClientRect(), d = Math.max(r.width, r.height) * 2.1, o = document.createElement('span');
  o.className = 'ripple';
  o.style.cssText = 'width:' + d + 'px;height:' + d + 'px;left:' + ((ev.clientX || r.left + r.width / 2) - r.left - d / 2) + 'px;top:' + ((ev.clientY || r.top + r.height / 2) - r.top - d / 2) + 'px';
  b.appendChild(o);
  setTimeout(function () { o.remove(); }, 520);
}

// Lets the icon move before the new page covers the screen.
function afterTap(ms, f) {
  if (busy) return;
  if (!app.animations) { f(); return; }
  busy = true;
  setTimeout(function () { busy = false; attempt(f); }, ms);
}

// Pulling the bar down: `onMove` follows the finger and `onEnd` tells whether it went far enough.
function draggable(el, allowed, onMove, onEnd) {
  var y0 = null, x0 = 0, dy = 0, dragging = false, startedAt = 0;
  el.addEventListener('touchstart', function (ev) {
    var t = ev.touches[0];
    y0 = ev.touches.length === 1 ? t.clientY : null; x0 = t.clientX; dy = 0; dragging = false; startedAt = Date.now();
  }, { passive: true });
  el.addEventListener('touchmove', function (ev) {
    if (y0 === null) return;
    var t = ev.touches[0], d = t.clientY - y0;
    if (!dragging) {
      if (Math.abs(d) < 3 && Math.abs(t.clientX - x0) < 3) return;
      if (Math.abs(t.clientX - x0) > Math.abs(d) || !allowed(d, ev)) { y0 = null; return; }
      dragging = true;
    }
    ev.preventDefault();
    dy = d;
    onMove(dy);
  }, { passive: false });
  function release(commit) {
    return function () {
      if (y0 !== null && dragging) onEnd(commit ? dy : 0, commit && Math.abs(dy) > 24 && Math.abs(dy) / (Date.now() - startedAt) > 0.45);
      y0 = null; dragging = false;
    };
  }
  el.addEventListener('touchend', release(true));
  el.addEventListener('touchcancel', release(false));
}

// ------------------------------------------------------------------ pages

function topPage() { return stack[stack.length - 1]; }

function openPage(name, args) {
  var p = { name: name, args: args || {}, el: document.createElement('div'), actions: {}, state: {} };
  p.el.className = 'page new' + (stack.length ? ' enters' : '');
  var before = topPage();
  stack.push(p);
  document.getElementById('pages').appendChild(p.el);
  if (before) before.el.classList.add('behind');
  if (before && before.mascot) before.mascot.setRunning(false);
  // the one below goes away once the new one is in: neither shown nor read aloud
  if (before) setTimeout(function () { if (before !== topPage()) before.el.style.visibility = 'hidden'; }, 280);
  draw(p);
  return p;
}

function draw(p) {
  var body = p.el.querySelector('.body'), y = body ? body.scrollTop : 0;
  attempt(function () {
    var html = PAGES[p.name](p);
    var canvas = p.canvas;
    // the cascade is only for the first time
    if (p.drawn) p.el.classList.remove('new');
    p.drawn = true;
    swapHtml(p.el, html);
    var panel = p.el.querySelector('.panel');
    if (panel && p.mood) {
      // the same drawing goes on, without restarting at every change on screen
      if (!canvas) {
        canvas = p.canvas = document.createElement('canvas');
        p.mascot = Mascot.create(canvas);
      }
      panel.appendChild(canvas);
      p.mascot.show(p.mood.id, p.mood.scenes, app.animations);
      p.mascot.setRunning(p === topPage() && !document.hidden);
    } else if (p.mascot) p.mascot.setRunning(false);
    if (p.onReady) p.onReady(p.el);
    bindDrawer(p);
  });
  body = p.el.querySelector('.body');
  if (body) body.scrollTop = y;
}

function closePage() {
  if (stack.length < 2) return false;
  var p = stack.pop(), now = topPage();
  now.el.style.visibility = '';
  now.el.offsetWidth;
  now.el.classList.remove('behind');
  if (p.mascot) p.mascot.setRunning(false);
  p.el.className = 'page exits';
  setTimeout(function () { p.el.remove(); }, app.animations ? 210 : 0);
  if (document.activeElement) document.activeElement.blur();
  draw(now);
  return true;
}

// The back button of the phone calls this; `false` = may leave the app.
function goBack() {
  var f = sheets[sheets.length - 1];
  if (f) {
    if (!f.pinned) { f.close(); if (f.onDismiss) f.onDismiss(); }
    return true;
  }
  // on the first run the user must choose where to save: back leaves the app
  return topPage().name !== 'welcome' && closePage();
}

// The drawer at the bottom of a page folds when pulled, and comes back with a pull or a tap.
function bindDrawer(p) {
  var g = p.el.querySelector('.drawer');
  if (!g || p.name === 'welcome') return;
  function backdrop() { return g.offsetHeight - 24; }
  function place(lowered, withMotion) {
    p.state.lowered = lowered;
    g.style.transition = withMotion ? '' : 'none';
    g.style.marginBottom = lowered ? -backdrop() + 'px' : '0px';
  }
  if (p.state.lowered) place(true, false);
  // its text may grow while it is folded
  if (window.ResizeObserver) new ResizeObserver(function () { if (p.state.lowered) place(true, false); }).observe(g);
  draggable(g, function (d) { return p.state.lowered ? d < 0 : d > 0; }, function (d) {
    g.style.transition = 'none';
    g.style.marginBottom = -Math.min(Math.max(p.state.lowered ? backdrop() + d : d, 0), backdrop()) + 'px';
  }, function (d, fast) { place(Math.abs(d) > 45 || fast ? !p.state.lowered : p.state.lowered, true); });
  g.addEventListener('click', function (ev) { if (ev.clientY - g.getBoundingClientRect().top < 24) place(!p.state.lowered, true); });
}

function sheet(html, actions, options) {
  var o = options || {}, el = document.createElement('div');
  el.innerHTML = '<div class="backdrop" data-action="goBack"></div><div class="sheet drawer"><div class="scroll">' + html + '</div></div>';
  var f = {
    el: el, actions: actions || {}, pinned: o.pinned, onDismiss: o.onDismiss,
    replace: function (h, side) { var r = el.querySelector('.scroll'); swapHtml(r, h); if (side) slideIn(r, side); },
    close: function () {
      var i = sheets.indexOf(f);
      if (i < 0) return;
      sheets.splice(i, 1);
      el.className = 'leaving';
      setTimeout(function () { el.remove(); }, app.animations ? 200 : 0);
    }
  };
  var g = el.querySelector('.sheet'), backdrop = el.querySelector('.backdrop');
  draggable(g, function (d, ev) {
    var r = el.querySelector('.scroll');
    return d > 0 && (r.scrollTop <= 0 || !r.contains(ev.target));
  }, function (d) {
    d = Math.max(d, 0);
    g.style.transition = backdrop.style.transition = 'none';
    g.style.transform = 'translateY(' + d + 'px)';
    backdrop.style.opacity = Math.max(1 - d / g.offsetHeight, 0);
  }, function (d, fast) {
    if (d > Math.min(110, g.offsetHeight / 3) || fast) { goBack(); return; }
    g.style.transition = backdrop.style.transition = '';
    g.style.transform = ''; backdrop.style.opacity = '';
  });
  if (document.activeElement) document.activeElement.blur();
  sheets.push(f);
  document.getElementById('sheets').appendChild(el);
  return f;
}

// The sidebar that opens from the "b": the whole app one tap away.
function menu() {
  var d = request('home'), el = document.createElement('div'), f;
  function item(a, v, icon, name, value, tone) {
    return '<button class="item" data-action="' + a + '" data-value="' + v + '">' + svg(icon) + '<span class="item-name">' + esc(name) + '</span>' + (value ? '<small class="' + (tone || '') + '">' + esc(value) + '</small>' : '') + '</button>';
  }
  function html() {
    var dark = document.documentElement.classList.contains('dark'), syncState = app.sync.state;
    return '<div class="cover">' + svg('LogoB', 'watermark') + svg('LogoText', 'name') + '<small>' + t('Bank and cash') + '</small><b style="font-size:' + fitFont(d.total, 30, 230) + 'px">' + esc(d.total) + '</b></div>' +
      '<div class="scroll"><div class="shortcuts">' +
      [['expense', 'ArrowUpRight', t('Expense')], ['income', 'ArrowDownLeft', t('Income')], ['transfer', 'ArrowLeftRight', t('Move')]].map(function (x) {
        return '<button data-action="add" data-value="' + x[0] + '"><span>' + svg(x[1]) + '</span>' + x[2] + '</button>';
      }).join('') + '</div>' +
      item('account', 'bank', 'CreditCard', t('In the bank'), d.bank) + item('account', 'cash', 'WalletMark', t('In cash'), d.cash) + item('account', 'all', 'PiggyBank', t('Your goals')) + item('fixBalance', '', 'Pencil', t('Fix balance')) + '<hr>' +
      item('statement', 'all', 'Receipt', t('Statement')) + item('openPage', 'bills', 'CalendarDays', t('Bills'), d.overdue ? t('Overdue') : '', 'warning') + item('openPage', 'limits', 'ChartPie', t('What I can spend'), d.exceeded ? t('Over') : '', 'bad') + '<hr>' +
      '<button class="item ' + (dark ? 'on' : '') + '" data-action="theme" role="switch" aria-checked="' + dark + '">' + svg(dark ? 'Moon' : 'Sun') + '<span class="item-name">' + t('Dark theme') + '</span><span class="switch"></span></button>' +
      item('openPage', 'settings', 'Settings', t('Settings')) + '</div>' +
      '<div class="footer">' + svg(syncState === 'local' ? 'Phone' : syncState === 'ok' ? 'Database' : syncState === 'relink' || syncState === 'syncing' ? 'RefreshCw' : 'Offline') + '<span>' + esc(app.sync.text) + '</span></div>';
  }
  function thenClose(a) { return function (v, b) { f.close(); a(v, b); }; }
  el.innerHTML = '<div class="backdrop" data-action="goBack"></div><div class="sidebar" role="dialog" aria-label="' + t('Menu') + '">' + html() + '</div>';
  f = {
    el: el, sidebar: true,
    actions: {
      add: thenClose(function (v) { openPage('entry', { kind: v }); }),
      account: thenClose(function (v) { openPage('account', { which: v }); }),
      fixBalance: thenClose(function () { fixBalanceOf(topPage().state.front || 'bank'); }),
      statement: thenClose(GLOBAL_ACTIONS.statement), openPage: thenClose(GLOBAL_ACTIONS.openPage),
      theme: function () {
        swapTheme(function () {
          request('set_preference', { key: 'theme', value: document.documentElement.classList.contains('dark') ? 'light' : 'dark' });
          draw(topPage());
          el.querySelector('.sidebar').classList.add('ready');
          swapHtml(el.querySelector('.sidebar'), html());
        });
      }
    },
    close: function () {
      var i = sheets.indexOf(f);
      if (i < 0) return;
      sheets.splice(i, 1);
      el.className = 'leaving';
      setTimeout(function () { el.remove(); }, app.animations ? 190 : 0);
    }
  };
  sheets.push(f);
  document.getElementById('sheets').appendChild(el);
}

// Dragging sideways also opens it (on the home page) and closes it.
var finger = null;
document.addEventListener('touchstart', function (ev) {
  finger = ev.touches.length === 1 && !(ev.target.closest && ev.target.closest('.flipper')) ? { x: ev.touches[0].clientX, y: ev.touches[0].clientY } : null;
}, { passive: true });
document.addEventListener('touchend', function (ev) {
  if (!finger) return;
  var t = ev.changedTouches[0], dx = t.clientX - finger.x, dy = Math.abs(t.clientY - finger.y), f = sheets[sheets.length - 1];
  finger = null;
  if (Math.abs(dx) < 70 || dy > Math.abs(dx) / 2) return;
  if (f && f.sidebar && dx < 0) f.close();
  else if (!f && dx > 0 && topPage().name === 'home') attempt(menu);
}, { passive: true });

function ask(title, text, yes, run, danger) {
  var f = sheet('<h2>' + esc(title) + '</h2><p>' + esc(text) + '</p>' + option('yes', danger ? 'Trash2' : 'Check', yes, 'on' + (danger ? ' danger' : '')) + option('no', 'X', t('Cancel')), {
    yes: function () { f.close(); run(); }, no: function () { f.close(); }
  });
}

document.addEventListener('click', function (ev) {
  var b = ev.target.closest ? ev.target.closest('[data-action]') : null;
  if (!b || b.disabled) return;
  var a = b.getAttribute('data-action'), v = b.getAttribute('data-value'), f = sheets[sheets.length - 1], p = topPage();
  var handler = (f && f.el.contains(b) ? f.actions[a] : p.actions[a]) || GLOBAL_ACTIONS[a];
  if (!handler) return;
  if (ev.clientX || ev.clientY) { tap.x = ev.clientX; tap.y = ev.clientY; }
  if (b.tagName === 'BUTTON') ripple(b, ev);
  if (b.hasAttribute('data-name')) {
    b.classList.add('bounce');
    setTimeout(function () { b.classList.remove('bounce'); }, 520);
    afterTap(170, function () { handler(v, b); });
  } else attempt(function () { handler(v, b); });
});

// Holding an icon shows its name.
document.addEventListener('contextmenu', function (ev) {
  var b = ev.target.closest ? ev.target.closest('[data-name]') : null;
  if (b) { ev.preventDefault(); notify(b.getAttribute('data-name')); }
});

var GLOBAL_ACTIONS = {
  goBack: function () { goBack(); },
  openPage: function (v) { openPage(v); },
  menu: function () { menu(); },
  account: function (v, b) {
    // the outline goes to the tapped card, as in the game
    var c = document.querySelectorAll('.chosen');
    for (var i = 0; i < c.length; i++) c[i].classList.remove('chosen');
    if (b.classList.contains('card') || b.classList.contains('savings')) b.classList.add('chosen');
    topPage().state.chosen = v;
    if (v !== 'all') topPage().state.front = v;
    afterTap(110, function () { openPage('account', { which: v }); });
  },
  statement: function (v) { openPage('statement', { which: v }); },
  item: function (v) { openItem(v); },
  signal: function () {
    if (app.sync.state === 'relink') request('relink_resume');
    else notify(app.sync.text, app.sync.state === 'error');
  }
};

// ------------------------------------------------------------------ home

var PAGES = {};

// The card flips between bank and cash: by dragging either way or with the dots.
function bindFlip(p, el) {
  var flipper = el.querySelector('.flipper'), dots = el.querySelector('.dots'), cards = flipper.children, start = null, dx = 0;
  function other() { return p.state.front === 'bank' ? 'cash' : 'bank'; }
  function place(x, withMotion) {
    // the hidden one waits on the side it will come in from
    var travel = flipper.offsetWidth + 30, i = p.state.front === 'bank' ? 0 : 1;
    [cards[i], cards[1 - i]].forEach(function (c, n) {
      c.style.transition = withMotion ? '' : 'none';
      c.style.transform = 'translateX(' + (n ? x + (x > 0 ? -travel : travel) : x) + 'px)';
      c.style.visibility = n && !x && !withMotion ? 'hidden' : '';
    });
  }
  function mark() {
    var bank = p.state.front === 'bank';
    dots.children[0].className = bank ? 'on' : ''; dots.children[1].className = bank ? '' : 'on';
    dots.setAttribute('aria-label', bank ? t('Show the cash') : t('Show the money in the bank'));
    cards[0].tabIndex = bank ? 0 : -1; cards[1].tabIndex = bank ? -1 : 0;
  }
  function flip(side) {
    var travel = flipper.offsetWidth + 30, outgoing = cards[p.state.front === 'bank' ? 0 : 1], incoming = cards[p.state.front === 'bank' ? 1 : 0];
    if (!dx) { place(side * -1, false); flipper.offsetWidth; }
    p.state.front = p.state.chosen = other();
    var c = el.querySelectorAll('.chosen');
    for (var i = 0; i < c.length; i++) c[i].classList.remove('chosen');
    incoming.classList.add('chosen');
    outgoing.style.transition = incoming.style.transition = ''; incoming.style.visibility = '';
    outgoing.style.transform = 'translateX(' + side * -travel + 'px)'; incoming.style.transform = 'translateX(0)';
    mark();
    // once out, it is also gone for the screen reader
    setTimeout(function () { if (cards[p.state.front === 'bank' ? 0 : 1] === incoming) outgoing.style.visibility = 'hidden'; }, 300);
  }
  p.flip = flip;
  flipper.addEventListener('touchstart', function (ev) { start = ev.touches.length === 1 ? ev.touches[0].clientX : null; dx = 0; }, { passive: true });
  flipper.addEventListener('touchmove', function (ev) {
    if (start === null) return;
    dx = ev.touches[0].clientX - start;
    if (dx) place(dx, false);
  }, { passive: true });
  function release(commit) {
    return function () {
      if (start === null) return;
      start = null;
      if (commit && Math.abs(dx) > 50) flip(dx < 0 ? 1 : -1);
      else if (dx) { place(dx > 0 ? 0.01 : -0.01, true); setTimeout(function () { if (start === null) place(0, false); }, 300); }
      dx = 0;
    };
  }
  flipper.addEventListener('touchend', release(true));
  flipper.addEventListener('touchcancel', release(false));
  place(0, false);
  mark();
}

function fixBalanceOf(kind) {
  var accounts = request('options').accounts;
  fixBalance((accounts.filter(function (c) { return c.kind === kind; })[0] || accounts[0]).id);
}

PAGES.home = function (p) {
  var d = request('home');
  app.version = d.version; app.sync = d.sync; app.new_version = d.new_version;
  applyPreferences(d.preferences);
  p.mood = d.mood;
  var which = p.state.chosen || 'bank', syncState = d.sync.state;
  p.state.front = p.state.front || 'bank';
  function ringClass(x) { return which === x ? ' chosen' : ''; }
  function card(x, value, icon, name) {
    return '<button class="card ' + (app.card === 'gray' ? 'gray ' : '') + x + ringClass(x) + '" data-action="account" data-value="' + x + '">' + svg('LogoB', 'watermark') + svg('LogoText', 'name') +
      '<span class="amount" style="font-size:' + fitFont(value, 44) + 'px">' + esc(value) + '</span><span class="pill">' + svg(icon) + name + '</span></button>';
  }
  p.firstRun = d.choose_mode;
  p.onReady = function (el) { bindFlip(p, el); };
  p.actions = {
    flip: function () { p.flip(1); }, fixBalance: function () { fixBalanceOf(p.state.front); },
    update: function () { if (window.Phone) window.Phone.openUrl(d.page); else window.open(d.page); }
  };
  // the app only tells and opens the project page: nothing is downloaded by itself
  var version = d.new_version ? '<button class="version new" data-action="update">' + svg('Download') + '<span><b>' + t('Update now') + '</b><small>' + esc(t('{version} is out', { version: d.new_version })) + '</small></span>' + svg('ChevronRight') + '</button>' :
    '<div class="version">' + (d.new_version === '' ? svg('Check') + esc(t('You have the newest version, {version}', { version: d.app })) : esc(t('Version {version}', { version: d.app }))) + '</div>';
  return '<div class="header"><button class="menu-button" data-action="menu" aria-label="' + t('Open menu') + '">' + svg('LogoB', 'logo') + '</button>' +
    (syncState === 'warning' || syncState === 'error' || syncState === 'relink' ? '<button class="signal' + (syncState === 'error' ? ' bad' : '') + '" data-action="signal" aria-label="' + t('Connection') + '">' + svg(syncState === 'relink' ? 'RefreshCw' : 'Offline') + '</button>' : '') +
    '<div class="faces" aria-hidden="true"><span class="face" style="background-image:url(img/face-happy.webp)"></span><span class="face" style="background-image:url(img/face-grumpy.webp)"></span></div></div>' +
    '<div class="body home">' +
    '<div class="flipper">' + card('bank', d.bank, 'CreditCard', t('In the bank')) + card('cash', d.cash, 'WalletMark', t('In cash')) + '</div>' +
    '<button class="dots" data-action="flip"><i class="' + (p.state.front === 'bank' ? 'on' : '') + '"></i><i class="' + (p.state.front === 'cash' ? 'on' : '') + '"></i></button>' +
    '<button class="savings' + ringClass('all') + '" data-action="account" data-value="all"><span class="panel"></span><span class="amount">' + esc(d.total) + '</span><span class="bar"><i style="width:' + Math.max(d.mood.progress * 100, 2) + '%"></i></span>' +
    '<span class="caption">' + esc(d.mood.missing || d.mood.name) + '</span><span class="pill">' + svg('PiggyBank') + t('Your goals') + '</span></button>' +
    '<div class="icon-row">' + icon('openPage', 'entry', 'Plus', t('Add')) + icon('fixBalance', '', 'Pencil', t('Fix balance')) +
    icon('openPage', 'bills', 'CalendarDays', t('Bills'), d.overdue && ['overdue', d.bills]) +
    icon('openPage', 'limits', 'ChartPie', t('What I can spend'), d.exceeded && ['exceeded', d.limits]) + '</div>' + version + '</div>';
};

// ------------------------------------------------------------------ one account

PAGES.account = function (p) {
  var q = p.args.which, d = request('account', { which: q });
  if (q === 'all') return goals(p, d);
  var o = request('statement', { which: q, limit: 5 });
  p.actions = {
    fixBalance: function (v) { fixBalance(v || d.accounts[0].id); },
    transfer: function () { openPage('entry', { kind: 'transfer', from: q }); },
    add: function () { openPage('entry', { account: q }); }
  };
  return header(q === 'cash' ? t('In cash') : t('In the bank')) + '<div class="body">' +
    '<div class="block"><div class="big" style="font-size:' + fitFont(d.balance, 40) + 'px">' + esc(d.balance) + '</div><span class="caption">' + t('Balance today') + '</span></div>' +
    '<div class="duo"><div><small>' + t('Came in this month') + '</small><b class="good truncate">' + esc(d.income) + '</b></div><div><small>' + t('Went out this month') + '</small><b class="truncate">' + esc(d.expenses) + '</b></div></div>' +
    (d.accounts.length > 1 ? '<div class="group">' + d.accounts.map(function (c) {
      return row(Object.assign({ a: 'fixBalance', v: c.id, name: c.name, sub: t('Fix balance'), value: c.balance }, accountIcon(c)));
    }).join('') + '</div>' : '') +
    '<div class="title">' + t('Latest ones') + '</div>' + daysHtml(o) + '</div>' +
    '<div class="drawer"><div class="pair">' + option('add', 'Plus', t('Add'), 'filled') + option('fixBalance', 'Pencil', t('Fix'), 'subtle') + '</div><div class="pair">' + option('transfer', 'ArrowLeftRight', t('Move'), 'subtle') + option('statement', 'Receipt', t('Statement'), 'subtle', q) + '</div></div>';
};

// The mascot card: everything there is, added up, and the goals it unlocks.
function goals(p, d) {
  var h = d.mood;
  p.mood = h;
  p.actions = { change: function () { openPage('settings', { tab: 'mascot' }); } };
  return header(t('Your goals'), '<button class="side" data-action="change" aria-label="' + t('Change the goals') + '">' + svg('Pencil') + '</button>') + '<div class="body"><div class="panel" style="margin-bottom:13px"></div>' +
    '<div class="block"><div class="big" style="font-size:' + fitFont(d.balance, 40) + 'px">' + esc(d.balance) + '</div><span class="caption" style="margin-top:4px">' + t('Bank and cash, added up') + '</span>' +
    '<span class="bar"><i style="width:' + Math.max(h.progress * 100, 2) + '%"></i></span><span class="caption">' + esc(h.missing || t('All goals reached')) + '</span></div>' +
    '<div class="group">' + h.list.map(function (m) {
      return '<div class="row goal' + (m.done ? ' done' : '') + '"><span class="tick">' + svg(m.done ? 'Check' : 'Lock') + '</span><span class="middle"><b>' + esc(m.name) + '</b><small>' + esc(m.value) + '</small></span>' + (m.now ? '<span class="now">' + t('Now') + '</span>' : '') + '</div>';
    }).join('') + '</div><div class="title">' + t('Where it is') + '</div><div class="group">' + d.accounts.map(function (c) {
      return row(Object.assign({ a: 'account', v: c.kind, name: c.name, value: c.balance, arrow: true }, accountIcon(c)));
    }).join('') + '</div></div>';
}

// The real balance changed without a transaction (interest, fee, change): the user says how much there is and the app adjusts.
function fixBalance(id) {
  var accounts = request('options').accounts, v = null, f;
  function current() { return accounts.filter(function (c) { return c.id === id; })[0]; }
  function show() {
    var c = current();
    f.replace('<h2>' + t('Fix balance') + '</h2>' + (accounts.length > 1 && accounts.length < 4 ? '<div class="inner">' + tabs('which', accounts.map(function (x) { return [x.id, x.name]; }), id) + '</div>' : '') +
      '<p>' + t('In the app: {amount}. How much is there really?', { amount: '<b>' + esc(c.balance) + '</b>' }) + '</p>' + moneyField('v', v || 0) + '<p id="difference" class="difference"></p>' + option('ok', 'Check', t('Fix'), 'on') + option('goBack', 'X', t('Cancel')));
    bindMoney(f.el, function (n) { v = n; showDifference(); });
    showDifference();
  }
  function showDifference() {
    var n = v === null ? 0 : v - current().cents, line = f.el.querySelector('#difference');
    line.textContent = v === null ? t('The adjustment does not change your income or expenses.') : !n ? t('It is already right.') : n > 0 ? t('{amount} more than in the app', { amount: money(n) }) : t('{amount} less than in the app', { amount: money(-n) });
    line.className = 'difference' + (n > 0 ? ' good' : '');
    f.el.querySelector('[data-action=ok]').disabled = v === null;
  }
  f = sheet('', {
    which: function (x) { id = x; v = null; show(); focusField(); },
    ok: function () { var r = request('set_balance', { account: id, value: v }); f.close(); finish(r); }
  });
  function focusField() { var i = f.el.querySelector('.money-input'); if (i && sheets.indexOf(f) >= 0) i.focus(); }
  show();
  setTimeout(focusField, 300);
}

function finish(r) {
  if (r && r.message) notify(r.message);
  draw(topPage());
}

// ------------------------------------------------------------------ statement

function daysHtml(o) {
  if (!o.days.length) return '<div class="group"><div class="empty">' + t('Nothing here yet.') + '</div></div>';
  return o.days.map(function (d) {
    return '<div class="note" style="margin-bottom:6px">' + esc(d.day) + '</div><div class="group">' + d.items.map(function (i) {
      return row({ a: 'item', v: i.id, color: i.color, name: i.name, sub: i.sub, value: i.value, valueTone: i.income ? 'good' : '' });
    }).join('') + '</div>';
  }).join('');
}

PAGES.statement = function (p) {
  var s = p.state;
  s.which = s.which || p.args.which || 'all'; s.query = s.query || ''; s.limit = s.limit || 60;
  function list() {
    var o = request('statement', { which: s.which, query: s.query, limit: s.limit });
    return daysHtml(o) + (o.has_more ? option('more', null, t('Show more'), 'subtle') : '');
  }
  p.actions = {
    which: function (v) { var o = ['all', 'bank', 'cash'], side = o.indexOf(v) - o.indexOf(s.which); s.which = v; s.limit = 60; draw(p); if (side) slideIn(p.el.querySelector('#list'), side > 0 ? 1 : -1); },
    more: function () { s.limit += 120; p.el.querySelector('#list').innerHTML = list(); }
  };
  p.onReady = function (el) {
    el.querySelector('#query').addEventListener('input', function () {
      s.query = this.value; s.limit = 60;
      attempt(function () { el.querySelector('#list').innerHTML = list(); });
    });
  };
  return header(t('Statement')) + '<div class="body">' + tabs('which', [['all', t('All')], ['bank', t('In the bank')], ['cash', t('In cash')]], s.which) +
    '<div class="search">' + svg('Search') + '<input class="field" id="query" placeholder="' + t('Search') + '" autocomplete="off" value="' + esc(s.query) + '"></div><div id="list">' + list() + '</div></div>';
};

function openItem(id) {
  var l = request('transaction', { id: id });
  if (!l.is_transfer) { openPage('entry', { edit: l }); return; }
  var f = sheet('<h2>' + esc(l.name) + '</h2><p>' + esc(t('{amount} on {date}', { amount: l.value, date: l.date })) + '<br>' + esc(l.from && l.to ? l.from + ' \u2192 ' + l.to : l.from || l.to) + '</p>' + option('erase', 'Trash2', t('Delete'), 'danger') + option('goBack', 'X', t('Close')), {
    erase: function () { f.close(); ask(t('Delete “{name}”?', { name: l.name }), t('The balance goes back to what it was.'), t('Delete'), function () { attempt(function () { finish(request('delete', { id: id })); }); }, true); }
  });
}

// ------------------------------------------------------------------ entry (expense, income, transfer)

PAGES.entry = function (p) {
  var o = request('options'), s = p.state, a = p.args;
  app.today = o.today;
  if (!s.kind) {
    var ed = a.edit;
    Object.assign(s, ed ? { id: ed.id, kind: ed.kind, value: ed.value, description: ed.description, date: ed.date, category: ed.category, account: ed.account, notes: ed.notes, to_pay: ed.to_pay, bill: ed.bill, touched: true }
      : { kind: a.kind || 'expense', value: 0, description: '', date: o.today, account: a.account === 'cash' ? o.cash : o.bank, to_pay: !!a.to_pay, times: 1, notes: '' });
    s.category = s.category || o.defaults[s.kind];
    s.from = a.from === 'cash' ? o.cash : o.bank; s.to = a.from === 'cash' ? o.bank : o.cash;
  }
  function account(id) { return o.accounts.filter(function (c) { return c.id === id; })[0] || o.accounts[0]; }
  function categoryById(id) { return o.categories.filter(function (c) { return c.id === id; })[0]; }
  function change(k, v) { s[k] = v; draw(p); }
  function accountRow(k, label) {
    var c = account(s[k]);
    return row(Object.assign({ a: 'account_' + k, name: c.name, sub: label + ' \u00b7 ' + c.balance, arrow: 'ChevronDown' }, accountIcon(c)));
  }
  function pickAccount(k) {
    var f = sheet('<h2>' + t('Which account?') + '</h2>' + o.accounts.map(function (c) { return row(Object.assign({ a: 'c', v: c.id, name: c.name, sub: c.balance, arrow: c.id === s[k] ? 'Check' : false }, accountIcon(c))); }).join(''), {
      c: function (v) {
        f.close();
        if (k === 'from' && v === s.to) s.to = s.from;
        if (k === 'to' && v === s.from) s.from = s.to;
        change(k, v);
      }
    });
  }
  p.isForm = true;
  p.actions = {
    kind: function (v) { s.kind = v; if (v !== 'transfer') { s.category = o.defaults[v]; s.touched = false; } draw(p); animate(p.el.querySelectorAll('.body > .group')[1], { opacity: 0, transform: 'translateY(14px)' }, { opacity: 1, transform: 'none' }, 260); },
    account_account: function () { pickAccount('account'); },
    account_from: function () { pickAccount('from'); },
    account_to: function () { pickAccount('to'); },
    category: function () {
      var f = sheet('<h2>' + t('Category') + '</h2>' + o.categories.filter(function (c) { return c.kind === s.kind; }).map(function (c) { return row({ a: 'c', v: c.id, color: c.color, name: c.name, arrow: c.id === s.category ? 'Check' : false }); }).join(''), {
        c: function (v) { f.close(); s.touched = true; change('category', v); }
      });
    },
    date: function () { calendar(s.date, function (v) { change('date', v); }); },
    paid: function () { change('to_pay', !s.to_pay); },
    times: function (v) { change('times', Math.min(Math.max(s.times + +v, 1), 120)); },
    ok: function () {
      var r = s.kind === 'transfer' ? request('transfer', { from: s.from, to: s.to, value: s.value, date: s.date }) : request('save', s);
      closePage();
      notify(r.message);
    },
    erase: function () {
      ask(t('Delete “{name}”?', { name: s.description }), t('The balance goes back to what it was.'), t('Delete'), function () { attempt(function () { var r = request('delete', { id: s.id }); closePage(); notify(r.message); }); }, true);
    }
  };
  p.onReady = function (el) {
    bindMoney(el, function (c) { s.value = c; showSentence(); });
    var d = el.querySelector('#description'), n = el.querySelector('#notes');
    if (d) d.addEventListener('input', function () {
      s.description = this.value;
      showSentence();
      if (s.touched) return;
      // the category follows what is being typed, until the user picks one
      var g = attempt(function () { return request('guess_category', { kind: s.kind, description: s.description }).category; }) || o.defaults[s.kind];
      if (g !== s.category) {
        s.category = g;
        var c = categoryById(g), b = el.querySelector('[data-action=category]');
        if (c) { b.querySelector('b').textContent = c.name; b.querySelector('.dot').style.background = c.color; }
      }
    });
    if (n) n.addEventListener('input', function () { s.notes = this.value; });
    showSentence();
    if (!s.id && !s.opened) { s.opened = true; setTimeout(function () { var i = el.querySelector('.money-input'); if (i && !sheets.length) i.focus(); }, 300); }
  };
  function showSentence() {
    var text, v = money(s.value), future = s.date > o.today;
    if (!s.value) text = t('Type the amount.');
    else if (s.kind === 'transfer') text = t('Move {amount} from {from} to {to}?', { amount: v, from: account(s.from).name, to: account(s.to).name });
    else if (s.kind === 'income' && s.times > 1) text = t('Add {amount} to {account} every month, {n} times?', { amount: v, account: account(s.account).name, n: s.times });
    else if (s.kind === 'income') text = t('Add {amount} to {account}?', { amount: v, account: account(s.account).name });
    else if (s.times > 1) text = t('{n} installments of {amount}?', { n: s.times, amount: v });
    else if (s.to_pay || future) text = t('Keep {amount} in Bills until you pay?', { amount: v });
    else text = t('Take {amount} from {account}?', { amount: v, account: account(s.account).name });
    p.el.querySelector('#sentence').textContent = text;
    p.el.querySelector('[data-action=ok]').disabled = !s.value;
  }
  var c = categoryById(s.category), isTransfer = s.kind === 'transfer', isExpense = s.kind === 'expense';
  return header(s.id ? t('Edit') : t('Amount'), s.id ? '<button class="side" data-action="erase" aria-label="' + t('Delete') + '">' + svg('Trash2') + '</button>' : '') + '<div class="body">' +
    tabs('kind', s.id ? [['expense', t('Expense')], ['income', t('Income')]] : [['expense', t('Expense')], ['income', t('Income')], ['transfer', t('Move')]], s.kind) +
    '<div class="group">' + moneyField('value', s.value) + '</div><div class="group">' +
    (isTransfer ? accountRow('from', t('Comes from')) + accountRow('to', t('Goes to')) : accountRow('account', isExpense ? t('Comes from') : t('Goes to')) +
      '<div class="row"><span class="mini hollow">' + svg('Pencil') + '</span><input class="field" id="description" maxlength="80" autocomplete="off" placeholder="' + (isExpense ? t('What was it?') : t('Where did it come from?')) + '" value="' + esc(s.description) + '"></div>' +
      row({ a: 'category', color: c ? c.color : '#999', name: c ? c.name : t('No category'), sub: t('Category'), arrow: 'ChevronDown' })) +
    row({ a: 'date', icon: 'CalendarDays', mini: 'hollow', name: longDate(s.date), sub: t('When'), arrow: 'ChevronDown' }) + '</div>' +
    (isTransfer || s.id ? '' : '<div class="group">' + (isExpense ? '<button class="row ' + (s.to_pay ? '' : 'on') + '" data-action="paid"><span class="middle"><b>' + t('Already paid') + '</b><small>' + t('When off, it goes to Bills') + '</small></span><span class="switch"></span></button>' : '') +
      '<div class="row"><span class="middle"><b>' + (isExpense ? t('Installments') : t('Repeat')) + '</b><small>' + (isExpense ? t('The amount is of each one') : t('Every month, on this day')) + '</small></span><span class="stepper"><button data-action="times" data-value="-1" aria-label="' + t('Fewer') + '">\u2212</button><b>' + s.times + 'x</b><button data-action="times" data-value="1" aria-label="' + t('More') + '">+</button></span></div></div>') +
    (isTransfer ? '' : '<div class="group"><div class="row"><input class="field" id="notes" maxlength="300" autocomplete="off" placeholder="' + t('Note (optional)') + '" value="' + esc(s.notes) + '"></div></div>') +
    '</div><div class="drawer short"><p id="sentence"></p>' + option('ok', 'Check', t('Confirm'), 'on') + option('goBack', 'X', t('Cancel')) + '</div>';
};

// ------------------------------------------------------------------ bills

PAGES.bills = function (p) {
  var d = request('bills', { month: p.state.month });
  app.today = request('options').today;
  p.actions = {
    month: function (v) { p.state.month = v; draw(p); [].forEach.call(p.el.querySelectorAll('.body > *:not(.month), .month b'), function (x) { slideIn(x, v === d.after ? 1 : -1); }); },
    bill: function (v) { paySheet(d.accounts.filter(function (c) { return c.id === v; })[0]); },
    add: function () { openPage('entry', { to_pay: true }); }
  };
  return header(t('Bills')) + '<div class="body"><div class="month"><button data-action="month" data-value="' + d.before + '" aria-label="' + t('Previous month') + '">' + svg('ChevronLeft') + '</button><b>' + esc(d.title) + '</b><button data-action="month" data-value="' + d.after + '" aria-label="' + t('Next month') + '">' + svg('ChevronRight') + '</button></div>' +
    '<div class="block"><div class="big" style="font-size:' + fitFont(d.missing, 38) + 'px">' + esc(d.missing) + '</div><span class="bar"><i style="width:' + d.progress * 100 + '%"></i></span><span class="caption">' +
    (d.accounts.length ? (d.open_count ? esc(t('To pay') + ' \u00b7 ' + t('{value} of {total} paid', { value: d.paid, total: d.total })) : t('Everything paid this month')) : t('No bills this month')) + '</span></div>' +
    (d.accounts.length ? '<div class="group">' + d.accounts.map(function (c) {
      return row({ a: 'bill', v: c.id, color: c.color, name: c.name, sub: c.sub, tone: c.tone, value: c.plain, arrow: c.is_open ? true : 'Check' });
    }).join('') + '</div>' : '') +
    '<div class="note">' + esc(t('Adding up every month, {amount} to pay.', { amount: d.future })) + '</div></div><div class="drawer">' + option('add', 'Plus', t('New bill to pay'), 'filled') + '</div>';
};

function paySheet(c) {
  var o = request('options'), s = { account: o.bank, date: o.today }, f;
  app.today = o.today;
  function edit() { f.close(); openItem(c.id); }
  if (!c.is_open) {
    f = sheet('<h2>' + esc(c.name) + '</h2><p>' + esc(c.plain) + ' \u00b7 ' + esc(c.sub) + '</p>' + option('no', 'RefreshCw', t('Not paid yet'), 'on') + option('edit', 'Pencil', t('Edit')) + option('goBack', 'X', t('Close')), {
      no: function () { f.close(); finish(request('mark_unpaid', { id: c.id })); }, edit: edit
    });
    return;
  }
  function html() {
    var k = o.accounts.filter(function (x) { return x.id === s.account; })[0];
    return '<h2>' + esc(c.name) + '</h2><p>' + esc(c.plain) + ' \u00b7 ' + esc(c.sub) + '</p>' + row(Object.assign({ a: 'account', name: k.name, sub: t('Comes from') + ' \u00b7 ' + k.balance, arrow: 'ChevronDown' }, accountIcon(k))) +
      row({ a: 'date', icon: 'CalendarDays', mini: 'hollow', name: longDate(s.date), sub: t('Payment day'), arrow: 'ChevronDown' }) + option('ok', 'Check', t('Paid'), 'on') + option('edit', 'Pencil', t('Edit')) + option('goBack', 'X', t('Cancel'));
  }
  f = sheet(html(), {
    account: function () {
      var g = sheet('<h2>' + t('Which account?') + '</h2>' + o.accounts.map(function (x) { return row(Object.assign({ a: 'c', v: x.id, name: x.name, sub: x.balance, arrow: x.id === s.account ? 'Check' : false }, accountIcon(x))); }).join(''), {
        c: function (v) { s.account = v; g.close(); f.replace(html()); }
      });
    },
    date: function () { calendar(s.date, function (v) { if (v > o.today) { notify(t('The payment cannot be on a future day.'), true); return; } s.date = v; f.replace(html()); }); },
    ok: function () { var r = request('pay', { id: c.id, account: s.account, date: s.date }); f.close(); finish(r); },
    edit: edit
  });
}

// ------------------------------------------------------------------ how much I can spend

PAGES.limits = function (p) {
  var d = request('limits');
  p.actions = {
    limit: function (v) {
      var c = d.limited.concat(d.unlimited).filter(function (x) { return x.id === v; })[0], n = c.monthly || 0;
      var f = sheet('<h2>' + esc(c.name) + '</h2><p>' + t('How much do you want to spend per month?') + ' ' + t('What is left in one month goes to the next.') + '</p>' + moneyField('v', n) + option('ok', 'Check', t('Save'), 'on') + (c.monthly ? option('removeLimit', 'Trash2', t('Remove the limit'), 'danger') : '') + option('goBack', 'X', t('Cancel')), {
        ok: function () { var r = request('set_limit', { id: v, value: n }); f.close(); finish(r); },
        removeLimit: function () { var r = request('set_limit', { id: v, value: 0 }); f.close(); finish(r); }
      });
      bindMoney(f.el, function (x) { n = x; });
    }
  };
  var turn = 2 * Math.PI * 52;
  return header(t('What I can spend')) + '<div class="body">' + (d.limited.length ? '<div class="title">' + esc(d.month) + '</div><div class="rings">' + d.limited.map(function (l) {
    return '<button class="ring" data-action="limit" data-value="' + l.id + '"><div class="wheel"><svg viewBox="0 0 116 116"><circle cx="58" cy="58" r="52"/>' + (l.progress > 0 ? '<circle class="level" cx="58" cy="58" r="52" stroke-linecap="round" style="stroke:' + (l.tone === 'bad' ? 'var(--bad)' : esc(l.color)) + ';stroke-dasharray:' + Math.min(l.progress, 1) * turn + ' ' + turn + '"/>' : '') + '</svg><div><b>' + esc(l.left_over) + '</b><small class="' + l.tone + '">' + esc(l.state) + '</small></div></div><b class="truncate" style="display:block;color:var(--ink);font-weight:600">' + esc(l.name) + '</b><small>' + esc(l.usage) + '</small>' + (l.leftover ? '<small>' + esc(l.leftover) + '</small>' : '') + '</button>';
  }).join('') + '</div>' : '<div class="block"><p>' + t('Choose how much you want to spend per month in each category.') + ' ' + t('What is left in one month goes to the next.') + '</p></div>') +
    (d.unlimited.length ? '<div class="title">' + t('No limit') + '</div><div class="group">' + d.unlimited.map(function (c) { return row({ a: 'limit', v: c.id, color: c.color, name: c.name, sub: c.spent ? t('Spent {amount}', { amount: c.spent }) : '', arrow: 'Plus' }); }).join('') + '</div>' : '') + '</div>';
};

// ------------------------------------------------------------------ settings

PAGES.settings = function (p) {
  var d = request('settings'), a = d.preferences, s = d.sync, tab = p.state.tab = p.state.tab || p.args.tab || 'appearance';
  applyPreferences(a);
  function languageName(code) { return (d.languages.filter(function (l) { return l.code === code; })[0] || {}).name; }
  function currencyName(code) { var m = d.currencies.filter(function (x) { return x.code === code; })[0]; return m.name + ' (' + m.symbol + ')'; }
  // everything on screen is written again
  function rewrite() { loadLanguage(); stack.forEach(draw); }
  function setPreference(key) { return function (v) { request('set_preference', { key: key, value: v }); draw(p); }; }
  p.mood = tab === 'mascot' ? d.mood : null;
  p.onReady = tab === 'mascot' ? function (el) { bindGoals(p, el, d); } : null;
  p.actions = {
    tab: function (v) {
      var o = ['appearance', 'mascot', 'data'], side = o.indexOf(v) - o.indexOf(tab);
      p.state.tab = v;
      draw(p);
      p.el.querySelector('.body').scrollTop = 0;
      if (side) slideIn(p.el.querySelector('#tab'), side > 0 ? 1 : -1);
    },
    goal: function (v) { typeGoal(+v, d); },
    resetGoals: function () { request('set_goal', {}); draw(p); notify(t('The original goals are back.')); },
    theme: function (v) { if (v !== a.theme) swapTheme(function () { setPreference('theme')(v); }); }, card: setPreference('card'),
    animations: function () { request('set_preference', { key: 'animations', value: a.animations ? 'off' : 'on' }); draw(p); },
    mode: function (v) {
      if (v === 'online') { if (!d.online) { if (d.saved) { request('go_online'); trackConnection(); } else connect(); } return; }
      if (d.online) ask(t('Save only on this phone?'), t('What you do stops going to the database. The connection stays saved for when you want to go back.'), t('Save only here'), function () { attempt(function () { finish(request('go_local')); }); });
    },
    language: function () {
      var f = sheet('<h2>' + t('Language') + '</h2>' + [{ code: 'auto', name: t('Automatic'), sub: t('Follows the phone') }].concat(d.languages).map(function (l) {
        return row({ a: 'c', v: l.code, name: l.name, sub: l.sub, arrow: l.code === a.language ? 'Check' : false });
      }).join(''), { c: function (v) { f.close(); request('set_preference', { key: 'language', value: v }); rewrite(); } });
    },
    currency: function () {
      var f = sheet('<h2>' + t('Main currency') + '</h2><p>' + t('Amounts already recorded are not converted.') + '</p>' + d.currencies.map(function (m) {
        return row({ a: 'c', v: m.code, name: m.name, value: m.symbol, arrow: m.code === d.currency ? 'Check' : false });
      }).join(''), { c: function (v) { f.close(); request('set_currency', { code: v }); rewrite(); } });
    },
    connection: function () { connect(); },
    forget: function () { ask(t('Forget the connection?'), t('The data stays in the database and on this phone. To go back, you will have to paste the line again.'), t('Forget'), function () { attempt(function () { finish(request('forget_connection')); }); }, true); },
    exportFile: function () {
      var r = request('export');
      if (window.Phone) window.Phone.saveFile(r.name, r.text);
      else saveInBrowser(r);
    },
    importFile: function () { if (window.Phone) window.Phone.openFile(); else pickFile(); },
    backups: function () {
      var c = request('backups');
      var f = sheet('<h2>' + t('Safety copies') + '</h2>' + c.map(function (x) { return row({ a: 'c', v: x.name, icon: 'Database', mini: 'hollow', name: x.reason, sub: x.when, arrow: true }); }).join(''), {
        c: function (v) { var r = request('read_backup', { name: v }); f.close(); importFile(r); }
      });
    }
  };
  var html = '<div class="body inner">' + tabs('tab', [['appearance', t('Appearance')], ['mascot', t('Mascot')], ['data', t('Data')]], tab).replace('"tabs"', '"tabs main"') + '<div id="tab">';
  if (tab === 'mascot') return header(t('Settings')) + html + goalsHtml(d) + '</div></div>';
  if (tab === 'appearance') return header(t('Settings')) + html + '<div class="block" style="text-align:left">' +
    tabs('theme', [['light', t('Light')], ['dark', t('Dark')], ['auto', t('Automatic')]], a.theme) + tabs('card', [['purple', t('Purple card')], ['gray', t('Gray card')]], a.card) +
    '<button class="row ' + (a.animations ? 'on' : '') + '" style="padding:0;margin:0;min-height:40px" data-action="animations"><span class="middle"><b>' + t('Animations') + '</b></span><span class="switch"></span></button></div>' +
    '<div class="group">' + row({ a: 'language', icon: 'Languages', mini: 'hollow', name: t('Language'), sub: a.language === 'auto' ? t('Automatic') + ' \u00b7 ' + languageName(L.code) : languageName(a.language), arrow: true }) +
    row({ a: 'currency', icon: 'Coins', mini: 'hollow', name: t('Main currency'), sub: currencyName(d.currency), arrow: true }) + '</div>' +
    '<div class="note" style="text-align:center">' + esc(t('Version {version}', { version: d.version })) + '</div></div></div>';
  return header(t('Settings')) + html + '<div class="title">' + t('Where to save') + '</div><div class="block" style="text-align:left">' + tabs('mode', [['local', t('Only on the phone')], ['online', t('Online')]], d.online || s.testing ? 'online' : 'local') +
    '<p class="note" style="margin:0 2px">' + esc(s.testing ? s.text : d.online ? s.text + (s.state === 'ok' ? ' \u00b7 ' + d.saved : '') : t('It is kept here and works without internet. To take it to another device, export a file.')) + '</p></div>' +
    (d.saved ? '<div class="group">' + row({ a: 'connection', icon: 'Database', mini: 'hollow', name: t('Change connection'), sub: d.saved, arrow: true }) + row({ a: 'forget', icon: 'X', mini: 'hollow', name: t('Forget the connection'), arrow: true }) + '</div>' : '') +
    '<div class="title">' + t('File') + '</div><div class="group">' + row({ a: 'exportFile', icon: 'Upload', mini: 'hollow', name: t('Export'), sub: t('A file that also opens on the PC'), arrow: true }) + row({ a: 'importFile', icon: 'Download', mini: 'hollow', name: t('Import'), sub: t('From the PC or another phone'), arrow: true }) +
    (d.backups ? row({ a: 'backups', icon: 'RefreshCw', mini: 'hollow', name: t('Safety copies'), sub: tn(d.backups, '{n} copy kept', '{n} copies kept'), arrow: true }) : '') + '</div>' +
    '<div class="note" style="text-align:center">' + esc(d.here.count) + '</div></div></div>';
};

// ------------------------------------------------------------------ mascot goals

function face(id) { return '<span class="face" style="background-image:url(img/face-' + id + '.webp)"></span>'; }

function goalsHtml(d) {
  return '<div class="panel" style="margin-bottom:13px"></div><p class="note">' + t('How much do you want to have for the mood to change? Drag the faces or tap the amount to type.') + '</p><div class="group goal-rows">' +
    '<div class="goal-row">' + face(d.moods[0].id) + '<b>' + esc(d.moods[0].name) + '</b><span class="below"></span></div>' +
    d.goals.map(function (m, i) {
      var h = d.moods[i + 1];
      return '<div class="goal-row"><b>' + esc(h.name) + '</b><button class="goal-value" data-action="goal" data-value="' + i + '" aria-label="' + esc(t('Amount for {mood}', { mood: h.name })) + '"></button>' +
        '<div class="slider" data-index="' + i + '" role="slider" aria-label="' + esc(h.name) + '"><span class="track"><i></i></span><span class="today-mark"></span><span class="handle">' + face(h.id) + '</span></div></div>';
    }).join('') + '</div><p class="note">' + esc(t('The little mark on each line is how much you have today: {amount}. The goals are the same on all your devices.', { amount: money(d.total) })) + '</p>' + (d.are_default ? '' : option('resetGoals', 'RefreshCw', t('Back to the original ones'), 'subtle'));
}

function bindGoals(p, el, d) {
  var g = d.steps, end = g.length - 1, goals = d.goals.slice();
  // where a value falls on the line, from 0 to 1; the steps are the round values
  function positionOf(v) {
    if (v <= g[0]) return 0;
    for (var i = 1; i <= end; i++) if (v <= g[i]) return (i - 1 + (v - g[i - 1]) / (g[i] - g[i - 1])) / end;
    return 1;
  }
  function place() {
    el.querySelector('.below').textContent = t('Less than {amount}', { amount: money(goals[0]) });
    [].forEach.call(el.querySelectorAll('.slider'), function (s, i) {
      var x = positionOf(goals[i]), y = positionOf(d.total);
      // the line has 24 px to spare on each side, half of the little face
      s.querySelector('.handle').style.left = 'calc((100% - 48px) * ' + x + ')';
      s.querySelector('.track i').style.width = x * 100 + '%';
      s.querySelector('.today-mark').style.left = 'calc(23px + (100% - 48px) * ' + y + ')';
      s.setAttribute('aria-valuetext', money(goals[i]));
      el.querySelectorAll('.goal-value')[i].textContent = money(goals[i]);
    });
  }
  function face(h) { if (p.mascot) p.mascot.show(h.id, h.scenes, app.animations); }
  [].forEach.call(el.querySelectorAll('.slider'), function (s, i) {
    var finger = null, y0 = 0, dragging = false, from = 0, min = 0, max = 0;
    var handle = s.querySelector('.handle'), track = s.querySelector('.track'), label = el.querySelectorAll('.goal-value')[i];
    s.addEventListener('touchstart', function (ev) {
      if (ev.touches.length > 1) return;
      finger = ev.touches[0].clientX; y0 = ev.touches[0].clientY; dragging = false;
      p.touching = true;
      clearTimeout(p.waiting);
    }, { passive: true });
    s.addEventListener('touchmove', function (ev) {
      if (finger === null) return;
      var x = ev.touches[0].clientX;
      if (!dragging) {
        // sideways changes the goal; up or down is the page scrolling
        if (Math.abs(ev.touches[0].clientY - y0) > Math.abs(x - finger)) { drop(false); return; }
        if (x === finger) return;
        // Android reports the first millimeters all at once: it only counts from here,
        // otherwise the little face would jump.
        dragging = true; finger = x; from = positionOf(goals[i]);
        // each one moves only between its neighbors, pushing nobody
        var allowed = g.filter(function (v) { return v > (i ? goals[i - 1] : 0) && v < (i < 2 ? goals[i + 1] : Infinity); });
        min = allowed.length ? Math.min(positionOf(allowed[0]), from) : from;
        max = allowed.length ? Math.max(positionOf(allowed[allowed.length - 1]), from) : from;
        s.classList.add('dragging');
        face(d.moods[i + 1]);
      }
      ev.preventDefault();
      // the little face sticks to the finger; the value is the closest round one
      var position = Math.min(Math.max(from + (x - finger) / track.offsetWidth, min), max), n = g[Math.round(position * end)];
      if (n > (i ? goals[i - 1] : 0) && n < (i < 2 ? goals[i + 1] : Infinity)) goals[i] = n;
      handle.style.left = 'calc((100% - 48px) * ' + position + ')';
      track.firstChild.style.width = position * 100 + '%';
      label.textContent = money(goals[i]);
      if (!i) el.querySelector('.below').textContent = t('Less than {amount}', { amount: money(goals[0]) });
    }, { passive: false });
    function drop(keepChange) {
      if (finger === null) return;
      finger = null;
      p.touching = false;
      if (dragging) {
        s.classList.remove('dragging');
        if (!keepChange) goals = d.goals.slice();
        else if (goals[i] !== d.goals[i]) attempt(function () { goals = request('set_goal', { which: i, value: goals[i] }); d.goals = goals.slice(); });
        place();
      }
      // the chosen face stays for a moment before going back to the current one
      if (dragging || p.stale) p.waiting = setTimeout(function () { if (topPage() === p && !p.touching) { p.stale = false; draw(p); } }, dragging && app.animations ? 700 : 0);
    }
    s.addEventListener('touchend', function () { drop(true); });
    s.addEventListener('touchcancel', function () { drop(false); });
  });
  place();
}

function typeGoal(i, d) {
  var v = 0, h = d.moods[i + 1];
  var f = sheet('<h2>' + esc(h.name) + '</h2><p>' + t('How much does it take to be like this? The other goals make room if needed.') + '</p>' + moneyField('v', 0) + option('ok', 'Check', t('Save'), 'on') + option('goBack', 'X', t('Cancel')), {
    ok: function () { request('set_goal', { which: i, value: v }); f.close(); draw(topPage()); }
  });
  function allowed() { f.el.querySelector('[data-action=ok]').disabled = !v; }
  bindMoney(f.el, function (n) { v = n; allowed(); });
  allowed();
  setTimeout(function () { var c = f.el.querySelector('.money-input'); if (c && sheets.indexOf(f) >= 0) c.focus(); }, 300);
}

function saveInBrowser(r) {
  var a = document.createElement('a');
  a.href = URL.createObjectURL(new Blob([r.text], { type: 'application/json' }));
  a.download = r.name;
  a.click();
}

function pickFile() {
  var i = document.createElement('input');
  i.type = 'file';
  i.onchange = function () { var l = new FileReader(); l.onload = function () { onFileRead(l.result); }; l.readAsText(i.files[0]); };
  i.click();
}

// Android delivers here what the user picked.
function onFileRead(text) {
  attempt(function () { importFile(request('read_file', { text: text })); });
}

function side(title, r) { return '<div class="row"><span class="middle"><b>' + esc(title) + '</b><small>' + esc(r.count) + ' \u00b7 ' + esc(r.latest) + '</small></span><span class="value">' + esc(r.balance) + '</span></div>'; }

function importFile(r) {
  function run(replace) { return function () { var x = request('import', { replace: replace }); f.close(); finish(x); }; }
  var f = sheet('<h2>' + t('Import file') + '</h2>' + side(t('In the file'), r.file) + side(t('On this phone'), r.here) + '<p style="margin-top:12px">' + (r.is_empty ? t('This phone is still empty.') : (r.online ? t('Merging keeps both sides. Replacing leaves only what is in the file, here and in the database.') : t('Merging keeps both sides. Replacing leaves only what is in the file.')) + ' ' + t('A copy of what is here is kept.')) + '</p>' +
    (r.is_empty ? option('replace', 'Check', t('Import'), 'on') : option('merge', 'Plus', t('Merge'), 'on') + option('replace', 'RefreshCw', t('Replace everything'))) + option('goBack', 'X', t('Cancel')), { merge: run(false), replace: run(true) });
}

// ------------------------------------------------------------------ database connection

var connection = null;

function connect() {
  var text = '';
  function html(error) {
    var waiting = error === true, insecure = error && error.without_tls;
    return '<h2>' + t('Connect to the database') + '</h2><p>' + t('Paste the PostgreSQL connection line. It is kept encrypted on this phone.') + '</p><input class="field" id="connection" type="password" autocomplete="off" placeholder="postgresql://..." ' + (waiting ? 'disabled' : '') + '>' +
      (error && !waiting ? '<div class="error">' + esc(error.text) + (insecure ? ' ' + t('The password and your data would cross the internet without protection.') : '') + '</div>' : '') + option('ok', 'Check', waiting ? t('Connecting…') : insecure ? t('Connect anyway') : t('Connect'), 'on') + option('quit', 'X', t('Cancel'));
  }
  function show(error) {
    connection.replace(html(error));
    var i = connection.el.querySelector('#connection');
    i.value = text;
    i.addEventListener('input', function () { text = this.value; connection.without_tls = false; });
    connection.el.querySelector('[data-action=ok]').disabled = error === true;
  }
  function quit() { connection = null; request('cancel_connection'); }
  connection = sheet('', {
    ok: function () {
      try { request('connect', { text: text, without_tls: !!connection.without_tls }); } catch (x) { show({ text: x.message }); return; }
      connection.testing = true;
      show(true);
    },
    quit: function () { connection.close(); quit(); }
  }, { onDismiss: quit });
  connection.show = show;
  show();
}

// "Online" with the connection already saved: just waits for the answer.
var awaiting = false;
function trackConnection() { awaiting = true; draw(topPage()); }

function chooseData() {
  var d = request('settings');
  function keep(side) { return function () { request('choose_data', { side: side }); f.close(); f = null; finish(); }; }
  var f = sheet('<h2>' + t('Which data do you want to use?') + '</h2><p>' + t('The database and this phone have different data. The other side is kept in a safety copy.') + '</p>' + side(t('In the database'), d.choice) + side(t('On this phone'), d.here) + option('bank', 'Database', t('Use the database one'), 'on') + option('here', 'Phone', t('Use the one on this phone')) + option('goBack', 'X', t('Cancel')),
    { bank: keep('bank'), here: keep('device') }, { onDismiss: function () { request('choose_data', { side: '' }); draw(topPage()); } });
}

// ------------------------------------------------------------------ back online

function relink() {
  var v = request('relink'), confirmed = false, f;
  if (!v) return;
  function html() {
    var d = confirmed && v.doubt, n = v.items.length;
    if (!d) return '<h2>' + t('You were offline') + '</h2><p>' + tn(n, '{n} change made on this phone has not reached the database yet. Link it now?', '{n} changes made on this phone have not reached the database yet. Link them now?') + '</p>' +
      v.items.slice(0, 4).map(function (i) { return '<div class="row"><span class="middle"><b class="truncate">' + esc(i.name) + '</b><small>' + esc(i.sub) + '</small></span></div>'; }).join('') + (n > 4 ? '<div class="note">' + t('and {n} more', { n: n - 4 }) + '</div>' : '') + option('yes', 'Check', t('Link'), 'on') + option('after', 'X', t('Not now'));
    function entry(from, t) { return '<div class="row"><span class="middle"><b class="truncate">' + esc(t.name) + '</b><small>' + from + ' \u00b7 ' + esc(t.sub) + (t.account ? ' \u00b7 ' + esc(t.account) : '') + '</small></span><span class="value">' + esc(d.value) + '</span></div>'; }
    return '<h2>' + t('Are you sure?') + '</h2><p>' + esc(t('The database already has a transaction of {amount} in the last 24 hours. Send yours too?', { amount: d.value })) + '</p>' + entry(t('Done here offline'), d.mine) + entry(t('Already in the database'), d.same) + (d.total > 1 ? '<div class="note" style="margin-top:10px">' + t('{value} of {total}', { value: d.which, total: d.total }) + '</div>' : '') +
      option('send', 'Check', t('Yes, send it'), 'on') + option('same', 'X', t('No, it is the same'));
  }
  function proceed() {
    if (v && v.doubt) { f.replace(html()); return; }
    var r = request('relink_confirm');
    f.close();
    finish(r);
  }
  function answer(send) { return function () { v = request('relink_answer', { send: send }); proceed(); }; }
  function postpone() { request('relink_postpone'); finish({ message: t('Everything is still kept here. Tap the icon at the top to link later.') }); }
  f = sheet(html(), { yes: function () { confirmed = true; proceed(); }, after: function () { f.close(); postpone(); }, send: answer(true), same: answer(false) }, { onDismiss: postpone });
}

// ------------------------------------------------------------------ first run

PAGES.welcome = function (p) {
  p.actions = {
    local: function () { request('go_local'); closePage(); },
    online: function () { connect(); }
  };
  return '<div class="welcome">' + svg('LogoB', 'b') + svg('LogoText', 't') + '<p>' + t('Your money, always in sight.') + '</p></div><div class="drawer"><p>' + t('Where do you want to save?') + ' ' + t('You can change it later.') + '</p>' +
    option('local', 'Phone', t('Only on this phone'), 'on') + option('online', 'Database', t('Online, together with the PC')) + '</div>';
};

// ------------------------------------------------------------------ what changes by itself

function poll() {
  if (document.hidden) return;
  attempt(function () {
    var n = request('news'), s = n.sync, p = topPage();
    var changed = n.version !== app.version || s.state !== app.sync.state || n.new_version !== app.new_version;
    app.version = n.version; app.sync = s; app.new_version = n.new_version;
    if (connection && connection.testing && !s.testing) {
      connection.testing = false;
      if (s.test_error) {
        connection.without_tls = s.test_error.without_tls;
        connection.show(s.test_error);
      } else {
        connection.close(); connection = null;
        if (p.name === 'welcome' && !s.choose) closePage();
        if (!s.choose) notify(t('Connected.'));
        changed = true;
      }
    }
    if (awaiting && !s.testing) {
      awaiting = false; changed = true;
      if (s.test_error) notify(s.test_error.text, true);
    }
    p = topPage();
    // with a finger on a control, waits for the release
    if (changed && p.touching) p.stale = true;
    else if (changed && !sheets.length && !p.isForm && !(document.activeElement && document.activeElement.tagName === 'INPUT')) draw(p);
    if (!sheets.length && !p.isForm) {
      if (s.choose) chooseData();
      else if (s.relink) relink();
      else if (p.name === 'welcome' && !request('home').choose_mode) closePage();
    }
  });
}

document.addEventListener('visibilitychange', function () {
  attempt(function () { request('set_visible', { visible: !document.hidden }); });
  var p = topPage();
  if (p && p.mascot) p.mascot.setRunning(!document.hidden);
  if (!document.hidden) poll();
});
// Android also calls this, when the phone goes from light to dark with the app open.
function onPhoneThemeChange() { if (app.theme === 'auto') attempt(function () { applyPreferences(app); }); }
window.matchMedia('(prefers-color-scheme: dark)').addListener(onPhoneThemeChange);

attempt(function () { request('set_visible', { visible: true }); });
attempt(loadLanguage);
var firstRun = openPage('home');
if (firstRun.firstRun) openPage('welcome').el.className = 'page';
setInterval(poll, 1000);
