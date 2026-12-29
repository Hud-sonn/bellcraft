// BellCraft's `figma` API shim. Everything here runs inside the plugin sandbox; document edits
// are queued as operations and applied by BellCraft in one undo step after the script finishes.
var __bellcraft_ops = [];
var __bellcraft_logs = [];
var __bellcraft_next = 1000000;
var __bellcraft_nodes = {};
var __bellcraft_handlers = {};
var __bellcraft_storage = {};
var __MIXED = { __mixed: true };
var MIXED = __MIXED;

function __emit(op) { __bellcraft_ops.push(op); }
function __log(msg) { __bellcraft_logs.push(String(msg)); }
function __clone(v) { return v === undefined ? undefined : JSON.parse(JSON.stringify(v)); }

function __hex2(n) { n = Math.max(0, Math.min(255, Math.round(n))); var s = n.toString(16); return s.length < 2 ? "0" + s : s; }
function __rgba(color, opacity) {
  if (!color) return "#000000";
  var r = color.r === undefined ? 0 : color.r, g = color.g === undefined ? 0 : color.g, b = color.b === undefined ? 0 : color.b;
  var a = (color.a === undefined ? 1 : color.a) * (opacity === undefined ? 1 : opacity);
  var hex = "#" + __hex2(r * 255) + __hex2(g * 255) + __hex2(b * 255);
  return a < 0.999 ? hex + __hex2(a * 255) : hex;
}
function __parseHex(hex) {
  if (typeof hex !== "string" || hex.charAt(0) !== "#") return { r: 0, g: 0, b: 0, a: 1 };
  var h = hex.slice(1);
  if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
  var a = h.length >= 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
  return { r: parseInt(h.slice(0, 2), 16) / 255, g: parseInt(h.slice(2, 4), 16) / 255, b: parseInt(h.slice(4, 6), 16) / 255, a: a };
}
function __paintToEngine(p) {
  if (typeof p === "string") return { type: "solid", color: p };
  if (!p) return null;
  if (p.type === "SOLID" || p.type === "solid") return { type: "solid", color: __rgba(p.color || __parseHex(p.color), p.opacity === undefined ? 1 : p.opacity) };
  if (p.type && p.type.indexOf("GRADIENT") === 0 || p.type === "linearGradient" || p.type === "radialGradient" || p.type === "angularGradient" || p.type === "diamondGradient") {
    var kind = p.type === "GRADIENT_LINEAR" ? "linearGradient" : p.type === "GRADIENT_RADIAL" ? "radialGradient" : p.type === "GRADIENT_ANGULAR" ? "angularGradient" : p.type === "GRADIENT_DIAMOND" ? "diamondGradient" : p.type;
    var stops = (p.gradientStops || []).map(function(s) { return __rgba(s.color, s.a === undefined ? 1 : s.a); });
    if (!stops.length) { var st = p.stops || []; stops = st.map(function(s) { return typeof s === "string" ? s : __rgba(s); }); }
    var out = { type: kind, stops: stops };
    if (p.gradientTransform && p.gradientTransform.length === 6) {
      var t = p.gradientTransform;
      out.from = [t[2] + 0.5, t[5] + 0.5];
      out.to = [t[0] + t[2] + 0.5, t[1] + t[5] + 0.5];
    }
    return out;
  }
  return null;
}
function __paintFromEngine(p) {
  if (typeof p === "string") { var c = __parseHex(p); return { type: "SOLID", color: { r: c.r, g: c.g, b: c.b }, opacity: c.a, visible: true }; }
  if (!p) return null;
  if (p.type === "solid") { var c2 = __parseHex(p.color || "#000000"); return { type: "SOLID", color: { r: c2.r, g: c2.g, b: c2.b }, opacity: c2.a, visible: true }; }
  return { type: "SOLID", color: { r: 0, g: 0, b: 0 }, opacity: 1, visible: true };
}
function __fillsToEngine(arr) {
  if (arr === __MIXED) return undefined;
  if (!Array.isArray(arr)) return [];
  var out = [];
  for (var i = 0; i < arr.length; i++) {
    if (arr[i] && arr[i].visible === false) continue;
    var p = __paintToEngine(arr[i]);
    if (p) out.push(p);
  }
  return out;
}
function __fillsFromEngine(arr) {
  if (!Array.isArray(arr)) return [];
  return arr.map(__paintFromEngine).filter(Boolean);
}
function __effectsToEngine(arr) {
  if (!Array.isArray(arr)) return [];
  var out = [];
  for (var i = 0; i < arr.length; i++) {
    var e = arr[i];
    if (!e || e.visible === false) continue;
    if (e.type === "DROP_SHADOW") out.push({ type: "dropShadow", color: __rgba(e.color, 1), offset: [e.offset ? e.offset.x : 0, e.offset ? e.offset.y : 0], radius: e.radius || 0, spread: e.spread || 0 });
    else if (e.type === "INNER_SHADOW") out.push({ type: "innerShadow", color: __rgba(e.color, 1), offset: [e.offset ? e.offset.x : 0, e.offset ? e.offset.y : 0], radius: e.radius || 0, spread: e.spread || 0 });
    else if (e.type === "LAYER_BLUR") out.push({ type: "layerBlur", radius: e.radius || 0 });
    else if (e.type === "BACKGROUND_BLUR") out.push({ type: "backgroundBlur", radius: e.radius || 0 });
  }
  return out;
}
function __effectsFromEngine(arr) {
  if (!Array.isArray(arr)) return [];
  return arr.map(function(e) {
    if (e.type === "dropShadow" || e.type === "innerShadow") {
      var c = __parseHex(e.color || "#00000040");
      return { type: e.type === "dropShadow" ? "DROP_SHADOW" : "INNER_SHADOW", color: c, offset: { x: (e.offset || [0, 0])[0], y: (e.offset || [0, 0])[1] }, radius: e.radius || 0, spread: e.spread || 0, visible: true };
    }
    return { type: e.type === "layerBlur" ? "LAYER_BLUR" : "BACKGROUND_BLUR", radius: e.radius || 0, visible: true };
  });
}
function __align(v) { return v ? String(v).toLowerCase() : v; }
function __autoResize(v) {
  return ({ NONE: "none", WIDTH_AND_HEIGHT: "widthAndHeight", HEIGHT: "height", TRUNCATE: "truncate", widthAndHeight: "widthAndHeight", height: "height", none: "none", truncate: "truncate" })[v] || v;
}
function __lineHeight(v) {
  if (v && typeof v === "object") return v.unit === "PERCENT" ? v.value + "%" : v.value;
  if (typeof v === "number") return v;
  return v;
}
function __letterSpacing(v) {
  if (v && typeof v === "object") return v.unit === "PERCENT" ? v.value + "%" : v.value;
  if (typeof v === "number") return v;
  return v;
}
function __figmaPropsToEngine(p) {
  var e = {};
  for (var k in p) {
    if (!Object.prototype.hasOwnProperty.call(p, k)) continue;
    var v = p[k];
    if (v === undefined) continue;
    if (k === "fills" || k === "strokes") { if (v !== __MIXED) e[k] = __fillsToEngine(v); }
    else if (k === "effects") e.effects = __effectsToEngine(v);
    else if (k === "strokes" ) {}
    else if (k === "strokeWeight") e.strokeWeight = v;
    else if (k === "strokeAlign") e.strokeAlign = __align(v);
    else if (k === "strokeDashes") e.dashes = v;
    else if (k === "strokeCap") e.strokeCap = __align(v);
    else if (k === "strokeJoin") e.strokeJoin = __align(v);
    else if (k === "dashPattern") e.dashes = v;
    else if (k === "cornerRadius") e.cornerRadius = v;
    else if (k === "topLeftRadius" || k === "topRightRadius" || k === "bottomLeftRadius" || k === "bottomRightRadius") {
      var ar = e.cornerRadius;
      if (typeof ar !== "number" && !Array.isArray(ar)) ar = [0, 0, 0, 0];
      if (typeof ar === "number") ar = [ar, ar, ar, ar];
      var idx = k === "topLeftRadius" ? 0 : k === "topRightRadius" ? 1 : k === "bottomRightRadius" ? 2 : 3;
      ar[idx] = v; e.cornerRadius = ar;
    }
    else if (k === "characters") e.characters = String(v);
    else if (k === "fontName") { if (v) { if (v.family !== undefined) e.fontFamily = v.family; if (v.style !== undefined) e.fontStyle = v.style; } }
    else if (k === "fontSize") e.fontSize = v;
    else if (k === "fontWeight") e.fontWeight = v;
    else if (k === "lineHeight") e.lineHeight = __lineHeight(v);
    else if (k === "letterSpacing") e.letterSpacing = __letterSpacing(v);
    else if (k === "textAlignHorizontal") e.textAlign = __align(v);
    else if (k === "textAlignVertical") { var ta = __align(v); e.textAlignVertical = ta === "center" ? "middle" : ta; }
    else if (k === "textAutoResize") e.textAutoResize = __autoResize(v);
    else if (k === "paragraphSpacing") e.paragraphSpacing = v;
    else if (k === "paragraphIndent") e.paragraphIndent = v;
    else if (k === "textCase") e.textCase = __align(v);
    else if (k === "textDecoration") e.textDecoration = __align(v);
    else if (k === "clipsContent") e.clip = !!v;
    else if (k === "layoutMode") e.layout = v === "NONE" ? null : __align(v);
    else if (k === "itemSpacing") e.gap = v;
    else if (k === "counterAxisSpacing") e.crossGap = v;
    else if (k === "primaryAxisAlignItems") { var pa = __align(v); e.mainAlign = pa === "space_between" ? "spaceBetween" : pa === "space_around" ? "spaceAround" : pa === "space_evenly" ? "spaceEvenly" : pa; }
    else if (k === "counterAxisAlignItems") e.crossAlign = __align(v);
    else if (k === "layoutSizingHorizontal") e.sizingH = __align(v);
    else if (k === "layoutSizingVertical") e.sizingV = __align(v);
    else if (k === "paddingLeft" || k === "paddingRight" || k === "paddingTop" || k === "paddingBottom") {
      var nm = "padding" + k.slice(7);
      e[nm] = v;
    }
    else if (k === "opacity") e.opacity = v;
    else if (k === "visible" || k === "locked") e[k] = !!v;
    else if (k === "name") e.name = String(v);
    else if (k === "x" || k === "y" || k === "width" || k === "height" || k === "rotation") e[k] = v;
    else if (k === "blendMode") e.blend = __align(v);
    else if (k === "isMask" || k === "maskType" || k === "showMask") e[k] = v;
    else if (k === "constrainProportions") e.constrainProportions = v;
  }
  return e;
}
function __figmaPropsFromEngine(p) {
  var o = {};
  for (var k in p) {
    if (!Object.prototype.hasOwnProperty.call(p, k)) continue;
    var v = p[k];
    if (k === "fills" || k === "strokes") o[k] = __fillsFromEngine(v);
    else if (k === "effects") o[k] = __effectsFromEngine(v);
    else if (k === "characters") o.characters = v;
    else if (k === "fontStyle") { o.fontName = { family: p.fontFamily || "Inter", style: v || "Regular" }; o.fontStyle = v; }
    else if (k === "fontFamily") { o.fontName = { family: v, style: p.fontStyle || "Regular" }; }
    else if (k === "textAlign") o.textAlignHorizontal = v ? String(v).toUpperCase() : v;
    else if (k === "textAlignVertical") o.textAlignVertical = v === "middle" ? "CENTER" : v ? String(v).toUpperCase() : v;
    else if (k === "textAutoResize") o.textAutoResize = __autoResize(v);
    else if (k === "clip") o.clipsContent = !!v;
    else if (k === "layout") o.layoutMode = v ? String(v).toUpperCase() : "NONE";
    else if (k === "gap") o.itemSpacing = v;
    else if (k === "crossGap") o.counterAxisSpacing = v;
    else if (k === "sizingH") o.layoutSizingHorizontal = String(v).toUpperCase();
    else if (k === "sizingV") o.layoutSizingVertical = String(v).toUpperCase();
    else if (k === "lineHeight" && typeof v === "string" && v.endsWith("%")) o.lineHeight = { unit: "PERCENT", value: parseFloat(v) };
    else if (k === "letterSpacing" && typeof v === "string" && v.endsWith("%")) o.letterSpacing = { unit: "PERCENT", value: parseFloat(v) };
    else if (k === "strokeAlign") o.strokeAlign = v ? String(v).toUpperCase() : v;
    else if (k === "strokeCap" || k === "strokeJoin") o[k] = v ? String(v).toUpperCase() : v;
    else if (k === "dashes") o.dashPattern = v;
    else if (k === "width" || k === "height") { o[k] = v; o.__resized = true; }
    else if (k === "x" || k === "y" || k === "rotation" || k === "opacity" || k === "visible" || k === "locked" || k === "name" || k === "cornerRadius" || k === "fontSize" || k === "fontWeight" || k === "strokeWeight") o[k] = v;
    else if (k === "blend") o.blendMode = v ? String(v).toUpperCase() : v;
  }
  return o;
}

function FigmaNode(raw, parent) {
  this._raw = raw || {};
  this._id = String(this._raw.id !== undefined ? this._raw.id : "");
  this._type = String(this._raw.type || "RECTANGLE").toUpperCase();
  this.id = this._id;
  this.type = this._type;
  this.parent = parent || null;
  this.children = [];
  this._p = __figmaPropsFromEngine(this._raw);
  if (this._p.fills === undefined) this._p.fills = [];
  if (this._p.strokes === undefined) this._p.strokes = [];
  if (this._p.effects === undefined) this._p.effects = [];
  if (this._p.x === undefined) this._p.x = 0;
  if (this._p.y === undefined) this._p.y = 0;
  if (this._p.width === undefined) this._p.width = 100;
  if (this._p.height === undefined) this._p.height = 100;
  if (this._p.opacity === undefined) this._p.opacity = 1;
  if (this._p.visible === undefined) this._p.visible = true;
  if (this._p.locked === undefined) this._p.locked = false;
  if (this._p.name === undefined) this._p.name = this._raw.name || "";
  if (this._p.characters === undefined && this._type === "TEXT") this._p.characters = this._raw.characters || "";
  this._pluginData = {};
  this._attached = !!parent;
  __bellcraft_nodes[this._id] = this;
  var kids = this._raw.children || [];
  for (var i = 0; i < kids.length; i++) {
    var c = new FigmaNode(kids[i], this);
    this.children.push(c);
  }
  delete this._p.__resized;
}
FigmaNode.prototype._sync = function(props) {
  var e = __figmaPropsToEngine(props);
  if (Object.keys(e).length) {
    __emit({ op: "set", id: this._id, props: e });
  }
};
FigmaNode.prototype._set = function(k, v) {
  this._p[k] = v;
  var obj = {}; obj[k] = v;
  var e = __figmaPropsToEngine(obj);
  if (Object.keys(e).length) __emit({ op: "set", id: this._id, props: e });
};
function __define(prop, key, convertOut, convertIn) {
  Object.defineProperty(FigmaNode.prototype, prop, {
    get: function() {
      if (key === "children") return this.children;
      return this._p[key];
    },
    set: function(v) {
      if (prop === "children") throw new Error("children is read-only");
      var val = convertOut ? convertOut(v) : v;
      this._set(key, val);
    },
    enumerable: true
  });
}
["name","x","y","rotation","opacity","visible","locked","cornerRadius","fontSize","fontWeight","lineHeight","letterSpacing","characters","textAlignHorizontal","textAlignVertical","textAutoResize","layoutMode","itemSpacing","counterAxisSpacing","clipsContent","strokeWeight","strokeAlign","strokeCap","strokeJoin","dashPattern","blendMode","fills","strokes","effects","fontName"].forEach(function(p) {
  if (p === "fills" || p === "strokes" || p === "effects") __define(p, p);
  else if (p === "fontName") {
    Object.defineProperty(FigmaNode.prototype, "fontName", { get: function() { return this._p.fontName || { family: this._p.fontFamily || "Inter", style: this._p.fontStyle || "Regular" }; }, set: function(v) { this._set("fontName", v); }, enumerable: true });
  } else __define(p, p);
});
Object.defineProperty(FigmaNode.prototype, "fontFamily", { get: function() { return this._p.fontName ? this._p.fontName.family : this._p.fontFamily; }, set: function(v) { var fn = this.fontName || { family: "Inter", style: "Regular" }; fn.family = v; this._set("fontName", fn); }, enumerable: true });
Object.defineProperty(FigmaNode.prototype, "fontStyle", { get: function() { return this._p.fontName ? this._p.fontName.style : this._p.fontStyle; }, set: function(v) { var fn = this.fontName || { family: "Inter", style: "Regular" }; fn.style = v; this._set("fontName", fn); }, enumerable: true });
Object.defineProperty(FigmaNode.prototype, "absoluteTransform", { get: function() { return [[1, 0, this._p.x || 0], [0, 1, this._p.y || 0]]; }, enumerable: true });
Object.defineProperty(FigmaNode.prototype, "absoluteBoundingBox", { get: function() { return { x: this._p.x || 0, y: this._p.y || 0, width: this._p.width || 0, height: this._p.height || 0 }; }, enumerable: true });
Object.defineProperty(FigmaNode.prototype, "width", { get: function() { return this._p.width || 0; }, set: function(v) { this._set("width", v); }, enumerable: true });
Object.defineProperty(FigmaNode.prototype, "height", { get: function() { return this._p.height || 0; }, set: function(v) { this._set("height", v); }, enumerable: true });
Object.defineProperty(FigmaNode.prototype, "primaryAxisSizingMode", { get: function() { return this._p.primaryAxisSizingMode || "FIXED"; }, set: function(v) { this._set("primaryAxisSizingMode", v); }, enumerable: true });
Object.defineProperty(FigmaNode.prototype, "counterAxisSizingMode", { get: function() { return this._p.counterAxisSizingMode || "FIXED"; }, set: function(v) { this._set("counterAxisSizingMode", v); }, enumerable: true });
FigmaNode.prototype.resize = function(w, h) { this._p.width = w; this._p.height = h; __emit({ op: "set", id: this._id, props: { width: w, height: h } }); };
FigmaNode.prototype.resizeWithoutConstraints = FigmaNode.prototype.resize;
FigmaNode.prototype.appendChild = function(child) {
  if (!child || !(child instanceof FigmaNode)) throw new Error("appendChild expects a node");
  if (child.parent) { var idx = child.parent.children.indexOf(child); if (idx >= 0) child.parent.children.splice(idx, 1); }
  child.parent = this; this.children.push(child);
  __emit({ op: "move", id: child._id, parent: this._id });
  return child;
};
FigmaNode.prototype.insertChild = function(index, child) {
  if (!child || !(child instanceof FigmaNode)) throw new Error("insertChild expects a node");
  if (child.parent) { var old = child.parent.children.indexOf(child); if (old >= 0) child.parent.children.splice(old, 1); }
  child.parent = this; this.children.splice(index, 0, child);
  __emit({ op: "move", id: child._id, parent: this._id, index: index });
  return child;
};
FigmaNode.prototype.remove = function() {
  if (this.parent) { var i = this.parent.children.indexOf(this); if (i >= 0) this.parent.children.splice(i, 1); }
  this.parent = null;
  __emit({ op: "remove", id: this._id });
};
FigmaNode.prototype.clone = function() {
  var copy = __createFrom(this._type, { x: this._p.x, y: this._p.y, width: this._p.width, height: this._p.height, name: this._p.name, characters: this._p.characters }, {});
  var props = {}; for (var k in this._p) { if (k !== "x" && k !== "y" && k !== "width" && k !== "height" && k !== "name" && k !== "characters") props[k] = this._p[k]; }
  for (var q in props) copy._p[q] = props[q];
  copy._sync(props);
  if (this.parent) { this.parent.insertChild(this.parent.children.indexOf(this) + 1, copy); }
  return copy;
};
FigmaNode.prototype.setPluginData = function(key, value) { this._pluginData[key] = value; };
FigmaNode.prototype.getPluginData = function(key) { return this._pluginData[key] || ""; };
FigmaNode.prototype.setRelaunchData = function() {};
FigmaNode.prototype.setRangeFills = function() {};
FigmaNode.prototype.setRangeFontName = function() {};
FigmaNode.prototype.setRangeFontSize = function() {};
FigmaNode.prototype.setRangeTextCase = function() {};
FigmaNode.prototype.setRangeTextDecoration = function() {};
FigmaNode.prototype.setRangeLetterSpacing = function() {};
FigmaNode.prototype.setRangeLineHeight = function() {};
FigmaNode.prototype.setRangeHyperlink = function() {};
FigmaNode.prototype.setRangeListOptions = function() {};
FigmaNode.prototype.setRangeTextStyleId = function() {};
FigmaNode.prototype.setRangeFillStyleId = function() {};
FigmaNode.prototype.setRangePluginData = function() {};
FigmaNode.prototype.getRangeFontName = function() { return this.fontName; };
FigmaNode.prototype.getRangeFontSize = function() { return this._p.fontSize || 12; };
FigmaNode.prototype.getRangeFills = function() { return this._p.fills; };
FigmaNode.prototype.getRangeCharacters = function() { return this._p.characters || ""; };
FigmaNode.prototype.findAll = function(cb) {
  var out = [];
  (function walk(n) { for (var i = 0; i < n.children.length; i++) { var c = n.children[i]; if (cb(c)) out.push(c); walk(c); } })(this);
  return out;
};
FigmaNode.prototype.findOne = function(cb) { var a = this.findAll(cb); return a.length ? a[0] : null; };
FigmaNode.prototype.findAllWithCriteria = function(criteria) {
  return this.findAll(function(n) {
    if (criteria.types && criteria.types.indexOf(n.type) < 0) return false;
    if (criteria.name && n.name !== criteria.name) return false;
    return true;
  });
};
FigmaNode.prototype.notify = function() {};
FigmaNode.prototype.exportAsync = function(settings) {
  var self = this;
  return new Promise(function(resolve) { __emit({ op: "export", id: self._id, format: settings && settings.format ? String(settings.format).toUpperCase() : "PNG" }); resolve(new Uint8Array(0)); });
};
FigmaNode.prototype.exportImageAsync = function() { return Promise.resolve(new Uint8Array(0)); };
FigmaNode.prototype.slash = function() {};

function __createFrom(type, init, props) {
  init = init || {};
  var temp = "tmp:" + (__bellcraft_next++);
  var raw = { id: temp, type: type, x: init.x || 0, y: init.y || 0, width: init.width, height: init.height, name: init.name || "" };
  if (type === "TEXT") { raw.characters = init.characters || ""; if (raw.width === undefined) raw.width = 0; if (raw.height === undefined) raw.height = 0; }
  if (raw.width === undefined) raw.width = 100;
  if (raw.height === undefined) raw.height = 100;
  var parent = figma.currentPage;
  if (init.parent) parent = init.parent;
  else if (init.parent === null) parent = null;
  var node = new FigmaNode(raw, type === "PAGE" ? null : parent);
  node._pending = {};
  var merged = {};
  for (var k in props) merged[k] = props[k];
  var passed = __figmaPropsToEngine(merged);
  if (type === "TEXT" && init.characters) passed.characters = init.characters;
  var spec = { temp: temp, type: type, x: init.x || 0, y: init.y || 0, width: raw.width, height: raw.height, name: init.name || undefined, props: passed };
  if (init.characters !== undefined) spec.characters = init.characters;
  if (parent) {
    spec.parent = parent._id;
    parent.children.push(node);
  }
  __emit({ op: "create", spec: spec });
  return node;
}

var figma = {
  mixed: __MIXED,
  root: null,
  currentPage: null,
  editorType: "figma",
  ui: {
    onmessage: null,
    on: function() {},
    close: function() { __emit({ op: "closeUI" }); },
    postMessage: function(msg) { __emit({ op: "uiMessage", message: msg }); },
    resize: function() {},
    show: function() {},
    hide: function() {}
  },
  loadFontAsync: function(font) { __log("loadFontAsync " + (font && font.family ? font.family : "")); return Promise.resolve(); },
  loadAllPagesAsync: function() { return Promise.resolve(); },
  listAvailableFontsAsync: function() { return Promise.resolve([]); },
  notify: function(msg) { __log(String(msg)); __emit({ op: "notify", message: String(msg) }); },
  closePlugin: function(msg) { __emit({ op: "closePlugin", message: msg === undefined ? "" : String(msg) }); },
  showUI: function(html, opts) { __emit({ op: "showUI", width: opts && opts.width, height: opts && opts.height }); },
  getNodeById: function(id) { return __bellcraft_nodes[String(id)] || null; },
  getNodeByIdAsync: function(id) { return Promise.resolve(__bellcraft_nodes[String(id)] || null); },
  on: function(name, cb) { __bellcraft_handlers[name] = cb; },
  once: function(name, cb) { __bellcraft_handlers[name] = cb; },
  off: function(name) { delete __bellcraft_handlers[name]; },
  viewport: { center: { x: 0, y: 0 }, zoom: 1, scrollAndZoomIntoView: function() {}, focus: function() {} },
  clientStorage: {
    get: function(key) { return Promise.resolve(__bellcraft_storage[key]); },
    set: function(key, value) { __bellcraft_storage[key] = value; __emit({ op: "storage", key: key, value: value }); return Promise.resolve(); },
    delete: function(key) { delete __bellcraft_storage[key]; return Promise.resolve(); },
    keys: function() { return Promise.resolve(Object.keys(__bellcraft_storage)); }
  },
  parameters: {},
  codegen: { languages: [], onGenerate: function() {} },
  variables: {},
  createRectangle: function() { return __createFrom("RECTANGLE", {}, {}); },
  createEllipse: function() { return __createFrom("ELLIPSE", {}, {}); },
  createFrame: function() { return __createFrom("FRAME", {}, { fills: [], clipsContent: true }); },
  createComponent: function() { return __createFrom("COMPONENT", {}, {}); },
  createText: function() { return __createFrom("TEXT", {}, { fontSize: 12, fontName: { family: "Inter", style: "Regular" }, fills: [{ type: "SOLID", color: { r: 0, g: 0, b: 0 }, opacity: 1 }] }); },
  createLine: function() { return __createFrom("LINE", {}, {}); },
  createVector: function() { return __createFrom("VECTOR", {}, {}); },
  createPolygon: function() { return __createFrom("POLYGON", {}, {}); },
  createStar: function() { return __createFrom("STAR", {}, {}); },
  createSlice: function() { return __createFrom("SLICE", {}, {}); },
  createPage: function() { throw new Error("createPage is not supported by BellCraft's Figma compatibility layer"); },
  createImage: function() { return { hash: "image" }; },
  createImageAsync: function() { return Promise.resolve({ hash: "image" }); },
  group: function(nodes, parent, index) {
    var p = parent || figma.currentPage;
    var box = { x: 1e9, y: 1e9, r: -1e9, b: -1e9 };
    for (var i = 0; i < nodes.length; i++) { var n = nodes[i]; box.x = Math.min(box.x, n.x); box.y = Math.min(box.y, n.y); box.r = Math.max(box.r, n.x + n.width); box.b = Math.max(box.b, n.y + n.height); }
    var g = __createFrom("FRAME", { x: box.x, y: box.y, width: box.r - box.x, height: box.b - box.y, name: "Group", parent: p }, { fills: [], clipsContent: false });
    for (var j = 0; j < nodes.length; j++) { var c = nodes[j]; c.x = c.x - box.x; c.y = c.y - box.y; g.appendChild(c); }
    if (index !== undefined) { var ci = g.parent.children.indexOf(g); if (ci >= 0) { g.parent.children.splice(ci, 1); g.parent.children.splice(index, 0, g); __emit({ op: "move", id: g._id, parent: p._id, index: index }); } }
    return g;
  },
  ungroup: function(node) { __log("ungroup unsupported for " + node.id); },
  flatten: function(node) { __log("flatten unsupported for " + node.id); return node; },
  combineAsVariants: function(nodes, parent) { return figma.group(nodes, parent); },
  createComponentFromNode: function(node) { return node; },
  base64Decode: function(s) { throw new Error("base64Decode is not available"); },
  base64Encode: function(s) { return s; },
  commitUndo: function() {},
  triggerUndo: function() {},
  setCurrentPageAsync: function(id) { return Promise.resolve(); },
  hasMissingFont: false
};

(function initSnapshot() {
  var snap = __bellcraft_snapshot || { id: "0", type: "PAGE", children: [] };
  var page = new FigmaNode(snap, null);
  page._type = "PAGE"; page.type = "PAGE"; page._p.name = snap.name || "Page 1";
  page.children = [];
  (function build(raw, parent) {
    var kids = raw.children || [];
    for (var i = 0; i < kids.length; i++) {
      var c = new FigmaNode(kids[i], parent);
      parent.children.push(c);
    }
  })(snap, page);
  figma.currentPage = page;
  figma.root = { id: "0", type: "DOCUMENT", name: "Document", children: [page], appendChild: function(c) { if (c && c._type === "PAGE") figma.currentPage = c; } };
  figma.root.children[0] = page;
})();
function __getSelection() {
  var ids = (__bellcraft_selection || []).map(String);
  var out = [];
  for (var i = 0; i < ids.length; i++) if (__bellcraft_nodes[ids[i]]) out.push(__bellcraft_nodes[ids[i]]);
  return out;
}
function __setSelection(nodes) {
  if (!Array.isArray(nodes)) nodes = [];
  var ids = [];
  for (var i = 0; i < nodes.length; i++) ids.push(String(nodes[i].id));
  __bellcraft_selection = ids;
  __emit({ op: "select", ids: ids });
}
Object.defineProperty(figma, "selection", { get: __getSelection, set: __setSelection, enumerable: true });
// Figma's real API exposes selection on the current PageNode as well (`figma.currentPage.selection`).
Object.defineProperty(FigmaNode.prototype, "selection", { get: __getSelection, set: __setSelection, enumerable: true });
