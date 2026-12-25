// Only loaded by web engines that miss something css/app.css uses (Android 5 and 6, old Safari): makes a style sheet from app.css
// that they understand. Colours are worked out here (oklch, color-mix), :has() and container sizes become attributes kept up to date.
(function () {
  var root = document.documentElement, link = document.querySelector('link[href="css/app.css"]'), style = document.createElement('style'), q = new XMLHttpRequest();
  q.open('GET', 'css/app.css', false); q.send();
  var src = q.responseText.replace(/\/\*[\s\S]*?\*\//g, ''), dark = window.matchMedia('(prefers-color-scheme: dark)');

  // ---------- colours: { l, c, h, a } ----------
  function rgb(o) {
    var h = o.h * Math.PI / 180, a = o.c * Math.cos(h), b = o.c * Math.sin(h);
    var l = Math.pow(o.l + 0.3963377774 * a + 0.2158037573 * b, 3), m = Math.pow(o.l - 0.1055613458 * a - 0.0638541728 * b, 3), s = Math.pow(o.l - 0.0894841775 * a - 1.291485548 * b, 3);
    var v = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s, -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s, -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s].map(function (x) {
      return Math.round(255 * Math.min(1, Math.max(0, x <= 0.0031308 ? 12.92 * x : 1.055 * Math.pow(x, 1 / 2.4) - 0.055)));
    });
    return o.a < 1 ? 'rgba(' + v.join(',') + ',' + +o.a.toFixed(4) + ')' : 'rgb(' + v.join(',') + ')';
  }
  function hex(t) {
    var v = [1, 3, 5].map(function (i) { var x = parseInt(t.substr(i, 2), 16) / 255; return x <= 0.04045 ? x / 12.92 : Math.pow((x + 0.055) / 1.055, 2.4); });
    var l = Math.cbrt(0.4122214708 * v[0] + 0.5363325363 * v[1] + 0.0514459929 * v[2]), m = Math.cbrt(0.2119034982 * v[0] + 0.6806995451 * v[1] + 0.1073969566 * v[2]), s = Math.cbrt(0.0883024619 * v[0] + 0.2817188376 * v[1] + 0.6299787005 * v[2]);
    var a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, b = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    return { l: 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, c: Math.sqrt(a * a + b * b), h: Math.atan2(b, a) * 180 / Math.PI, a: 1 };
  }
  function mix(x, p, y, r) { // like color-mix(in oklch, x p, y r)
    var sum = p + r, k = p / sum, a = x.a * k + y.a * (1 - k);
    if (!a) return { l: 0, c: 0, h: 0, a: 0 };
    var hx = x.a && x.c > 1e-4 ? x.h : y.h, hy = y.a && y.c > 1e-4 ? y.h : hx, d = ((hy - hx) % 360 + 540) % 360 - 180;
    return { l: (x.l * x.a * k + y.l * y.a * (1 - k)) / a, c: (x.c * x.a * k + y.c * y.a * (1 - k)) / a, h: hx + d * (1 - k), a: a * Math.min(1, sum) };
  }

  // ---------- reading the sheet ----------
  function close(t, i) { for (var d = 0; i < t.length; i++) { if (t[i] === '(' || t[i] === '{') d++; else if ((t[i] === ')' || t[i] === '}') && !--d) return i; } return t.length; }
  function each(t, start, open, f) { // replaces every start...(...) or start...{...}
    var out = '', i;
    while ((i = t.indexOf(start)) >= 0) { var o = t.indexOf(open, i), e = close(t, o); out += t.slice(0, i) + f(t.slice(i + start.length, o), t.slice(o + 1, e)); t = t.slice(e + 1); }
    return out + t;
  }
  function vars(start) { var i = src.indexOf(start), m = {}; src.slice(i, close(src, src.indexOf('{', i))).replace(/(--[\w-]+)\s*:\s*([^;}]+)/g, function (_, k, v) { m[k] = v.trim(); }); return m; }
  var light = vars(':root {'), night = vars(':root[data-theme="dark"] {'), HUE = /oklch\(([\d.]+) ([\d.]+) (var\(--\w+\)|[\d.]+)(?: \/ ([\d.]+))?\)/g;

  // :has() -> an attribute on the element, as strong as what stood inside
  var has = [], boxes = [], rules = [], own = {}, base = src.replace(/@supports selector\(:has\(a\)\)/g, '@media all');
  base = base.replace(/([^{},;]*):has\(((?:[^()]|\([^()]*\))*)\)/g, function (_, before, inner) {
    var k = before.trim() + '|' + inner, i = has.map(function (x) { return x.k; }).indexOf(k), n = (inner.match(/[.:]/g) || []).length;
    if (i < 0) i = has.push({ k: k, on: before.trim(), find: (inner[0] === '>' ? ':scope ' : '') + inner }) - 1;
    return before + new Array(n + 1).join('[data-has' + i + ']');
  });
  // container queries -> an attribute, container units -> variables, both set from the measured size
  base = each(base, '@container', '{', function (cond, body) {
    var i = rules.push(cond.match(/(min|max)-(width|height): \d+/g).map(function (x) { var p = /(min|max)-(width|height): (\d+)/.exec(x); return { max: p[1] === 'max', side: p[2], px: +p[3] }; })) - 1;
    return body.replace(/([^{}]+)\{/g, function (_, s) { return s.split(',').map(function (x) { return x.replace('.pcard', '.pcard:where([data-cq' + i + '])'); }).join(',') + '{'; });
  });
  base = base.replace(/([^{}]+)\{([^{}]*)container-type: (inline-)?size;/g, function (_, s, before, inline) { boxes.push(s.trim()); return s + '{' + before + (inline ? '' : 'contain: size layout style;'); })
    .replace(/([\d.]+)cq([whi])/g, 'calc($1 * var(--cq$2))').replace(/([\d.]+)dvh/g, '$1vh');
  // colours with the hue of a player or a swatch: the app asks for them (ndOld.hue)
  base = base.replace(HUE, function (all, l, c, h, a) {
    var n = /^var\((--(?:ph|sh))\)$/.exec(h); if (!n) return all;
    var list = own[n[1]] = own[n[1]] || [], k = [l, c, a || 1].join(), i = list.indexOf(k); if (i < 0) i = list.push(k) - 1;
    return 'var(' + n[1] + '-' + i + ')';
  });

  function build() {
    var set = root.getAttribute('data-theme'), all = Object.assign({}, light, set === 'dark' || (set !== 'light' && dark.matches) ? night : {}), h = parseFloat(root.style.getPropertyValue('--h')), extra = '', count = 0;
    if (isNaN(h)) h = parseFloat(light['--h']);
    function color(t, over) {
      t = t.trim(); var m = /^var\((--[\w-]+)\)$/.exec(t);
      if (m) return color(m[1] === '--c-bg' ? over : all[m[1]], over);
      if (t[0] === '#') return hex(t);
      if (t === 'transparent') return { l: 0, c: 0, h: 0, a: 0 };
      HUE.lastIndex = 0; m = HUE.exec(t); return { l: +m[1], c: +m[2], h: m[3] === 'var(--h)' ? h : m[3] === 'var(--h3)' ? h + 70 : +m[3], a: m[4] ? +m[4] : 1 };
    }
    function mixed(t, over) {
      var part = t.split(/,(?![^(]*\))/).slice(1).map(function (x) { var p = /^(.*?)(?:\s+([\d.]+)%)?$/.exec(x.trim()); return { t: p[1], p: p[2] ? p[2] / 100 : null }; }), a = part[0], b = part[1];
      if (a.t === 'currentColor') return 'rgba(128,128,128,' + a.p + ')';
      return rgb(mix(color(a.t, over), a.p, color(b.t, over), b.p === null ? 1 - a.p : b.p));
    }
    var css = each(base, 'color-mix', '(', function (_, t) {
      if (t.indexOf('--c-bg') < 0) return mixed(t);
      var n = '--mix' + count++;
      base.replace(/(\.c-\w+) \{ --c-bg: (var\([^)]*\))/g, function (_, cls, v) { extra += cls + '{' + n + ':' + mixed(t, v) + '}'; });
      return 'var(' + n + ')';
    }).replace(HUE, function (t) { return rgb(color(t)); });
    style.textContent = ':root{--cqw:3.6px;--cqi:1.6px;--cqh:2px}' + css + extra;
  }

  // ---------- the page ----------
  var known = new WeakSet(), sizes = window.ResizeObserver && new ResizeObserver(function (list) {
    list.forEach(function (x) {
      var s = x.contentRect, e = x.target; if (!s.width) return;
      e.style.setProperty('--cqw', s.width / 100 + 'px'); e.style.setProperty('--cqi', s.width / 100 + 'px'); e.style.setProperty('--cqh', s.height / 100 + 'px');
      rules.forEach(function (r, i) { mark(e, 'data-cq' + i, r.every(function (c) { return c.max ? s[c.side] <= c.px : s[c.side] >= c.px; })); });
    });
  });
  function mark(e, name, on) { if (e.hasAttribute(name) !== !!on) { if (on) e.setAttribute(name, ''); else e.removeAttribute(name); } }
  function all(s, f) { Array.prototype.forEach.call(document.querySelectorAll(s), f); }
  function look() {
    has.forEach(function (x, i) { all(x.on, function (e) { mark(e, 'data-has' + i, e.querySelector(x.find)); }); });
    if (sizes) boxes.forEach(function (s) { all(s, function (e) { if (!known.has(e)) { known.add(e); sizes.observe(e); } }); });
  }
  build(); link.parentNode.insertBefore(style, link.nextSibling); link.disabled = true;
  new MutationObserver(look).observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: ['class'] });
  var state = function () { return root.getAttribute('data-theme') + root.style.getPropertyValue('--h'); }, last = state();
  function again() { var s = state(); if (s !== last) { last = s; build(); } }
  new MutationObserver(again).observe(root, { attributes: true, attributeFilter: ['style', 'data-theme'] });
  dark.addListener(build);

  window.ndOld = {
    /** oklch(l c h) as rgb() */
    color: function (l, c, h) { return rgb({ l: l, c: c, h: h, a: 1 }); },
    /** The colours of the sheet for one hue: '--ph' or '--sh', as text for a style attribute */
    hue: function (name, h) { return (own[name] || []).map(function (k, i) { var v = k.split(','); return ';' + name + '-' + i + ':' + rgb({ l: +v[0], c: +v[1], h: +h, a: +v[2] }); }).join(''); }
  };
})();
