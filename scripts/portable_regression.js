'use strict';
// Regression guards for the SHIPPED product: the native Win32 bar. This suite
// used to cover the retired Electron app's portability layer and pure logic
// (sysfs readers, metrics dirty tracking, JS defaults, the token tracker);
// that tree is gone and its guards went with it. What remains must hold for
// every release: the first-run config template the native bar writes
// (g_template in native/src/p_ui.c, read as JSONC by the C parser) is valid
// JSONC and ships NEUTRAL defaults - nothing read, nothing personal.
//
//   node scripts/portable_regression.js

const fs = require('fs');
const path = require('path');
// Each source file is read ONCE up front; the thematic blocks below work from
// this snapshot instead of re-loading the same file inside their own scope.
const sources = {
  p_ui: fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_ui.c'), 'utf8'),
  p_tokens: fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_tokens.c'), 'utf8'),
  p_agg: fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_agg.c'), 'utf8'),
  chocobar: fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'chocobar.c'), 'utf8'),
};

let failures = 0;
function check(name, ok, detail) {
  console.log(`${ok ? 'PASS' : 'FAIL'}: ${name}${detail ? '  [' + detail + ']' : ''}`);
  if (!ok) failures++;
}

// --- native first-run template neutrality -------------------------------------
// The native bar writes its OWN starting file (g_template in native/src/p_ui.c).
// It must ship neutral: every usage source and board provider off, so an
// untouched install reads nothing and makes no request. Decode the C string,
// strip the JSONC comments and assert meaning from the parsed object.
{
  const c = sources.p_ui;
  const m = c.match(/static const char \*g_template =([\s\S]*?);\n/);
  const decode = (body) => (body.match(/"((?:[^"\\]|\\.)*)"/g) || [])
    .map((s) => s.slice(1, -1))
    .map((s) => s.replace(/\\(.)/g, (_m, ch) => {
      // fail loudly: a mishandled escape would let the neutrality checks pass
      // against mangled text instead of the shipped template
      const map = { n: '\n', r: '\r', t: '\t', '"': '"', '\\': '\\' }[ch];
      if (map === undefined) throw new Error('unsupported escape \\' + ch + ' in g_template - teach decode() about it');
      return map;
    }))
    .join('');
  const stripComments = (s) => {
    let out = '', inStr = false;
    for (let i = 0; i < s.length; i++) {
      const ch = s[i];
      if (inStr) { out += ch; if (ch === '"') inStr = false; continue; }
      if (ch === '"') { inStr = true; out += ch; continue; }
      if (ch === '/' && s[i + 1] === '/') {
        while (i < s.length && s[i] !== '\n') i++;
        out += '\n';
        continue;
      }
      out += ch;
    }
    return out;
  };
  let tpl = null, err = '';
  if (!m) {
    check('template: g_template found in p_ui.c', false);
  } else {
    try { tpl = JSON.parse(stripComments(decode(m[1]))); } catch (e) { err = String((e && e.message) || e); }
    check('template: parses as JSONC (braces balance, every string closes)', tpl !== null, err);
  }
  if (tpl) {
    const tok = tpl.tokens || {};
    const mod = tpl.modules || {};
    const srcs = Array.isArray(tok.sources) ? tok.sources : [];
    check('template: every documented root key present',
      ['bar', 'theme', 'dashboard', 'tokens', 'modules', 'subs', 'terminal', 'general']
        .every((k) => k in tpl));
    check('template: tokens master off and every source off',
      tok.enabled === false && srcs.length > 0 && srcs.every((s) => s.enabled === false),
      `enabled=${tok.enabled} sources=${srcs.length} on=${srcs.filter((s) => s.enabled).length}`);
    // a source path is a directory of JSONL files the in-process scan walks; a
    // SQLite database is NOT one (that store arrives via tokens.cachePath), so
    // such an entry ships a switch that silently does nothing
    check('template: no source points at a SQLite database',
      srcs.every((s) => !/\.(sqlite|sqlite3|db)$/i.test(String(s.path || ''))));
    check('template: pet chip and subs board ship off',
      !!(mod.pet && mod.pet.enabled === false) && !!(tpl.subs && tpl.subs.enabled === false));
    // the estimator of blind turns: an estimate is not a measurement, so the
    // template ships it ON and says so, and its constants stay overridable in
    // the config file rather than being baked into the source
    check('template: estimateMissingUsage on by default',
      tok.estimateMissingUsage === true);
    check('template: estimate block absent by default (built-ins apply)',
      !('estimate' in tok));
    check('template: no personal identifiers in the template',
      !/tyanw|mnsky|firstmate|captain|crewmate|remielle/i.test(decode(m[1])));
    // No provider may ship a credential path that names a specific third-party
    // harness unless that harness IS the provider (chatgpt/zai ship their own
    // tool's default). The antigravity entry once shipped another agent tool's
    // auth path, which no ordinary user has, and a refreshed token is written
    // back to whatever path is configured - so a vendor name there is a real
    // hazard, not just a bad example.
    const provs = (tpl.subs && Array.isArray(tpl.subs.providers)) ? tpl.subs.providers : [];
    check('template: antigravity ships no default credential path',
      provs.filter((p) => p.type === 'antigravity').every((p) => !p.authPath),
      JSON.stringify(provs.filter((p) => p.type === 'antigravity').map((p) => p.authPath)));
  }
}

// --- C-side estimator guards --------------------------------------------------
// The estimator (native/src/p_tokens.c) decides WHICH lines are counted and how,
// and the config parser (native/src/chocobar.c) decides the constants. Both are
// easy to break in a way that only shows up as a slightly wrong number months
// later, so pin the properties that make the estimate honest.
{
  const pt = sources.p_tokens;
  const cb = sources.chocobar;

  // a bridge turn must be judged by its route, not by a hardcoded provider list:
  // mimo rows have been toggled off and on, and workbuddy-2 appeared later, so any
  // such list is wrong the day a route changes. The code consults the set of
  // routes that DID report in the same file, no route name is compiled in, and
  // the match is an exact comma-delimited element test (a substring test matched
  // "mimo" inside "mimo-desktop" and read a blind turn on the shorter route as
  // an aborted reporting one). tokRealHas delegates that judgment to the shared
  // tokProvIn matcher, which compares whole elements case-folded.
  check('estimator: blindness is decided from the file\'s own reporting routes',
    /tokRealHas\(real, pv\)/.test(pt) && /blind = 0/.test(pt)
    && /return tokProvIn\(real, pv, \(int\)strlen\(pv\)\)/.test(pt)
    && /static int tokProvIn\(const char \*list, const char \*pv, int pl\)/.test(cb)
    && /\(int\)\(segEnd - p\) == pl && tokNIeq\(p, pv, pl\)/.test(cb)
    && !/strstr\(real, pv\)/.test(pt),
    'an exact comma-delimited element match, never a substring test');
  check('estimator: no provider name is compiled in as a quoted literal',
    !/"(workbuddy|mimo[-a-z]*|antigravity|codebuddy)"/i.test(pt),
    'a bridge list would rot the moment a route changes');

  // the running total must persist, or an appended read would restart the
  // transcript from zero and estimate the tail as if the session were tiny
  check('estimator: chars/real persist in the cursor file',
    /"chars"/.test(pt) && /"real"/.test(pt) && /cur->chars = chars/.test(pt));

  // saturation is what stops a long transcript estimating at tens of millions of
  // tokens; without it a single turn is larger than any context window
  check('estimator: prompt is capped', /if \(prompt > saturate\) prompt = saturate;/.test(pt));

  // it must never replace a turn that DID report: a positive usage sum goes
  // through the normal path unmarked, and only a sum of zero reaches the
  // estimate, whose rows are the only ones flagged as estimated
  check('estimator: only all-zero usage is estimated',
    /if \(sum > 0\) \{/.test(pt) && /else if \(estimating\) \{/.test(pt)
    && /rmodel, rmlen, 0, tmask\);/.test(pt)
    && /rmodel, rmlen, 1, tmask\);/.test(pt),
    'a real row is never flagged, an estimated row always is');

  // on by default, with the constants in config and a sane floor
  check('config: estimateMissingUsage defaults to on',
    /tokensEnabled = jboolDefault\(js, t, jobjGet\(js, t, toks, "enabled"\), 1\);[\s\S]{0,1500}tokEstimate = jboolDefault\(js, t, jobjGet\(js, t, toks, "estimateMissingUsage"\), 1\);/.test(cb));
  check('config: the three constants are configurable',
    /"inputFactor"/.test(cb) && /"saturateTokens"/.test(cb) && /"outputFactor"/.test(cb));
  check('config: constants fall back on a zero/negative value',
    /if \(c->tokEstIn\s+<= 0\)/.test(cb) && /if \(c->tokEstSat\s+<= 0\)/.test(cb)
    && /if \(c->tokEstOut\s+<= 0\)/.test(cb));
}

// --- version sync -------------------------------------------------------------
// version.h calls itself the single source of truth for the shipped version,
// but package.json and package-lock.json repeat the number by hand, and git
// history shows the copies drifting apart on hand bumps. The binary only ever
// reads version.h, so pin the three-way agreement here: a bump that misses a
// copy fails the suite instead of shipping disagreeing metadata.
{
  const vh = fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'version.h'), 'utf8');
  const m = vh.match(/#define CB_VER_STR\s+"([^"]+)"/);
  const pkg = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'package.json'), 'utf8'));
  const lock = JSON.parse(fs.readFileSync(path.join(__dirname, '..', 'package-lock.json'), 'utf8'));
  const lockRoot = lock.packages && lock.packages[''] ? lock.packages[''].version : undefined;
  check('version: version.h declares CB_VER_STR', !!m);
  // The numeric triple feeds version.rc's FILEVERSION/PRODUCTVERSION, which no
  // other check reads: a bump that edits only CB_VER_STR would ship an exe whose
  // string resource says one version and whose numeric file version says another.
  // Match an anchored, ACTIVE define and require exactly one: the preprocessor
  // uses the last effective definition and ignores commented-out text, so a
  // first-textual-match regex would accept a stray duplicate or a commented one.
  const nums = ['MAJOR', 'MINOR', 'PATCH'].map((k) => {
    const active = vh.split('\n').filter((line) => new RegExp(`^#define CB_VER_${k}\\s+\\d+`).test(line));
    const n = active.length === 1 ? active[0].match(new RegExp(`^#define CB_VER_${k}\\s+(\\d+)`)) : null;
    return n ? n[1] : null;
  });
  check('version: the numeric triple matches CB_VER_STR',
    !!m && nums.every((n) => n !== null) && nums.join('.') === m[1],
    `numeric=${nums.join('.')} str=${m ? m[1] : '?'}`);
  if (m) {
    check('version: package.json, package-lock.json, and version.h agree',
      pkg.version === m[1] && lock.version === m[1] && lockRoot === m[1],
      `version.h=${m[1]} package.json=${pkg.version} lock=${lock.version}/${lockRoot}`);
  }
}

// --- autostart follows the exe when it moves ----------------------------------
// The Run value is written first-run-only from whatever path the exe was
// launched out of. The shipped app is a single portable exe a user may move
// after running it once, so a stored path that no longer matches the running
// one must be repaired - otherwise every boot starts a stale copy, or nothing
// at all when that copy is gone. The heal must (a) rewrite on a mismatch, and
// (b) leave an absent value alone, because absence is the user's "off".
{
  const ui = sources.p_ui;
  const heal = ui.match(/static void autoStartHeal\(void\) \{([\s\S]*?)\n\}/);
  check('autostart: a moved exe is rewritten on mismatch',
    !!heal && /lstrcmpiW\(cur, want\)/.test(heal[1]) && !/lstrcmpW\(cur, want\)/.test(heal[1]),
    'case-insensitive compare: Windows paths differ in case');
  check('autostart: an absent Run value is left alone',
    !!heal && /RegGetValueW\([^]*?!= ERROR_SUCCESS\) return;/.test(heal[1]),
    'no value = the user turned it off; healing it back on would be wrong');
  check('autostart: the heal runs on every load after the first-run write',
    /if \(freshInstall && g_cfg\.autoStart\) autoStartSet\(1\);\s*\n\s*else autoStartHeal\(\);/.test(ui),
    'first run writes, every later run repairs');
}

// --- the live token scan re-stages history whenever the seed moves -------------
// The dashboard's totals are two halves: the Electron cache (the seed, holding
// history) and the live JSONL scan, which stages only records NEWER than the
// seed's boundary. On a seed re-read the drain wipes the aggregates and rebuilds
// them from the staged records alone, so that scan MUST read every file from
// byte 0 - resuming from a per-file cursor would omit the records above the
// boundary that sit earlier in each file, and the history would vanish from the
// board. Measured 2026-10-10: without this, a restart collapsed ~9.0B to 3.5M.
// The inverse matters too: forcing it on EVERY scan re-adds the whole history
// each pass (measured 9.0B -> 36.0B -> 45.0B). Replay is required at startup,
// when the boundary moves, or when a seed reread actually resets aggregates.
// Unchanged warm scans must stay incremental. Executable restart/reset
// coverage lives in token_regression.py; these older text guards are retained.
{
  const tk = sources.p_tokens;
  const seed = tk.match(/void tokLiveSeed\(long long cacheMaxTs[\s\S]*?\n\}/);
  check('tokens: a moved seed boundary forces a full re-read',
    !!seed && /if \(g_cacheMaxTs != cacheMaxTs\) g_tokForceFullRead = 1;/.test(seed[0]),
    'a seed re-read rebuilds the live half from scratch, so cursors must be bypassed');
  check('tokens: seed handling does NOT force an unconditional full re-read',
    !!seed && !/^\s*g_tokForceFullRead = 1;\s*$/m.test(seed[0]),
    'unconditional would re-add all history every 60s and inflate the totals');
  check('tokens: the scan honours the forced full read',
    /if \(c && !g_tokFullReadNow && c->size == fsz/.test(tk)
      && /long long from = \(c && !g_tokFullReadNow\) \? c->size : 0;/.test(tk),
    'both the unchanged-file skip and the resume offset must bypass the cursor');
  check('tokens: the forced flag is consumed by the scan, not left set',
    /int fullRead = g_tokForceFullRead;\s*\n\s*g_tokForceFullRead = 0;/.test(tk),
    'left set, every later rescan would re-read from byte 0');
  // TokKeys is a pre-wrapped COPY of TokSource's field names (a key is the name
  // in quotes plus a colon; the record needle is copied bare). Neither size is
  // derived from the other, so the pair is pinned at compile time: a field
  // that outgrows its key, or a needle longer than its copy, fails the build
  // on all three platforms instead of overflowing sprintf at runtime.
  check('tokens: the key buffers are pinned to the source fields at compile time',
    /_Static_assert\(sizeof\(\(\(TokSource \*\)0\)->kIn\) \+ TOK_KEY_WRAP <= sizeof\(\(\(TokKeys \*\)0\)->k\[0\]\)/.test(tk) &&
    /_Static_assert\(sizeof\(\(\(TokSource \*\)0\)->record\) <= sizeof\(\(\(TokKeys \*\)0\)->rec\)/.test(tk) &&
    /sizeof\(\(\(TokKeys \*\)0\)->k\) \/ sizeof\(\(\(TokKeys \*\)0\)->k\[0\]\) == 6 &&\s*\n\s*sizeof\(\(\(TokKeys \*\)0\)->len\) \/ sizeof\(\(\(TokKeys \*\)0\)->len\[0\]\) == 6/.test(tk) &&
    /sizeof\(\(\(TokSource \*\)0\)->kModel\) >= sizeof\(TOK_DFLT_MODEL\)/.test(tk),
    'without them a field that outgrows its buffer overflows sprintf when a source is scanned');
}

// --- Linux bar: the invariants a reviewer cannot see in a screenshot -------------
// These are the three bugs found while bringing the bar up on this machine, each
// of which produced a window that LOOKED right and did not work. They are cheap
// text guards because each one is a single missing line whose absence is silent.
{
  const lx = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  check('linux: the window selects an ARGB visual',
    /XMatchVisualInfo\(g_dpy, g_screen, 32, TrueColor, &vinfo\)/.test(lx)
      && /g_depth = 32;/.test(lx),
    'on the default 24-bit visual the alpha channel is dropped and the bar renders as a dark grey strip');
  check('linux: the window passes CWEventMask',
    /CWBackPixel \| CWBorderPixel \|\s*\n?\s*CWColormap \| CWEventMask/.test(lx),
    'without it the server drops every button event: visible, correct and completely inert');
  check('linux: each frame clears the surface and the text path',
    /CAIRO_OPERATOR_SOURCE/.test(lx) && /cairo_new_path\(g_cr\);\s*\n\s*cairo_set_operator\(g_cr, CAIRO_OPERATOR_OVER\);/.test(lx),
    'a bar repainted in place accumulates glyphs from earlier frames');
  check('linux: the shape comes from the rectangles it builds',
    /XFixesCreateRegion\(g_dpy, rects, nr\)/.test(lx)
      && /XFixesSetWindowShapeRegion\(g_dpy, g_win, ShapeBounding, 0, 0, g_region\)/.test(lx),
    'building a rounded shape and then shaping to an empty region makes the bar unclickable');
}

// --- shared icon geometry ----------------------------------------------------------
// The icon paths moved out of p_icons.c into p_svg.c so the Windows GDI+ renderer
// and the Linux cairo renderer stroke the SAME geometry. A renderer that grew its
// own copy would drift, and the icons are the product's look.
{
  const svg = fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_svg.c'), 'utf8');
  const icons = sources.p_ui.replace(/x/g, 'x'); // keep the snapshot usage explicit
  check('svg: the path data lives in p_svg.c, not the Windows renderer',
    /static const SvgPart SVG_P\[\]\[3\] = \{/.test(svg)
      && !/static const SvgPart SVG_P\[\]\[3\] = \{/.test(icons));
  check('svg: both renderers include the shared geometry header',
    /#include "svg_geometry.h"/.test(fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_icons.c'), 'utf8'))
      && /#include "svg_geometry.h"/.test(fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'icons_cairo.c'), 'utf8')),
    'one shape definition, one flattener, two strokes');
  check('svg: the flattener is what both builds call',
    /static void svgFlattenAll\(void\)/.test(svg)
      && /svgFlattenAll\(\);/.test(fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_icons.c'), 'utf8')),
    'the Windows startup path must reach the shared flattener, not a local copy');
}

// --- bar.align and the geometry bridge ----------------------------------------------
// "As long as the terminal" needs two halves that must agree on their contract:
// the KWin helper publishes (class, width, x, y, screenWidth) in LOGICAL pixels,
// and the bar scales them. A mismatch here is invisible (a bar of the wrong width)
// rather than an error, so it is guarded.
{
  const lx = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  const js = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'geomwatch.js'), 'utf8');
  const cf = fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'chocobar.c'), 'utf8');
  check('align: bar.align is parsed and clamped to 0..2',
    /c->barAlign\s*=\s*jintTok\(js, t, jobjGet\(js, t, bar, "align"\)/.test(cf)
      && /if \(c->barAlign > 2\) c->barAlign = 2;/.test(cf),
    '0 = centre, 1 = match the active window, 2 = full screen');
  check('align: the helper sends the five fields the bar decodes',
    /callDBus\("org\.chocobar\.Geom", "\/ChocobarGeom", "org\.chocobar\.Geom", "Report",/.test(js)
      && /DBUS_TYPE_STRING, &cls,[\s\S]{0,400}DBUS_TYPE_INT32, &width,[\s\S]{0,400}DBUS_TYPE_INT32, &x,[\s\S]{0,400}DBUS_TYPE_INT32, &y,[\s\S]{0,400}DBUS_TYPE_INT32, &screenW/.test(
           fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'geomdbus.c'), 'utf8')),
    'a field added on one side and not the other silently misaligns the width');
  check('align: the bar scales logical geometry into device pixels',
    /\*outW = \(int\)\(g_geom\.width \* g_scale \+ 0\.5\)/.test(lx)
      && /\*outX = \(int\)\(g_geom\.x \* g_scale \+ 0\.5\)/.test(lx),
    'KWin reports logical px; the X window is device px');
  check('align: a stale geometry report is not trusted',
    /time\(NULL\) - g_geomAt < 30/.test(lx),
    'a KWin script that stopped must not pin the bar to a window that is gone');
  check('linux: a file source is scanned, not silently skipped',
    /static void tokScanFileSource/.test(fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_tokens.c'), 'utf8'))
      || /tokScanDir\(parent, 0, s->app, &tk, cfg, s->totalMask, s->ledger\)/.test(fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_tokens.c'), 'utf8')),
    'magpie keeps ONE ledger file; the walk only enumerated directories, so that source contributed nothing');
}

// --- the Linux board, menu and font -------------------------------------------------
// Each guard below is a bug that shipped in the first Linux cut and that a
// screenshot could not catch: a dashboard that silently created no window, a menu
// that closed itself, a font setting that was ignored, and an X resource leak.
{
  const lx = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  const menu = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'menu.c'), 'utf8');
  const dash = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'dash.c'), 'utf8');
  const icons = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'icons_cairo.c'), 'utf8');
  check('linux: the cairo context is destroyed before its surface',
    /if \(g_cr\) \{ cairo_destroy\(g_cr\); g_cr = NULL; \}\s*\n\s*if \(g_surf\) \{ cairo_surface_destroy\(g_surf\); g_surf = NULL; \}/.test(lx),
    'a context outliving its surface raised thousands of RenderBadPicture errors');
  // BOTH boards ride the bar's own 32-bit ARGB visual (pass 2: the rounded
  // corners shape anti-aliases only on a 32-bit surface). The old check pinned
  // DefaultVisual because depth 24 + ARGB visual failed XCreateWindow; the
  // bar's visual is created WITH depth 32, so that failure mode is gone and
  // the invariant to guard is "same visual + depth as the bar".
  check('linux: both boards use the bar ARGB visual and depth, not a mismatched one',
    /Visual \*dvis = g_visual;/.test(lx) && /int ddepth = g_depth;/.test(lx),
    'a depth-24 default visual makes the rounded-corner shape aliased and an ARGB/depth mismatch fails XCreateWindow silently');
  check('linux: the menu does not close on FocusOut',
    /case FocusOut:[\s\S]{0,600}?break;/.test(menu) && !/case FocusOut:\s*\n\s*\/\/[^\n]*\n\s*done = 1;/.test(menu),
    'an immediate FocusOut closed the menu a millisecond after it opened');
  check('linux: the menu coalesces Expose instead of repainting per event',
    /while \(XPending\(dpy\)\)/.test(menu),
    'painting from inside an Expose handler spun an expose storm');
  check('linux: the font goes through fontconfig, not a hand-parsed name',
    /FcNameParse\(/.test(lx) && /FcFontMatch\(/.test(lx),
    'cairo toy select_font_face ignores CSS stacks, aliases and generic families');
  check('linux: the battery is drawn dynamically',
    /void svgDrawBattery\(/.test(icons) && /svgDrawBattery\(g_cr, g_m\.battPct, g_m\.battAc/.test(lx),
    'the static shell shows no charge level, no low-red and no charging bolt');
  check('linux: the dashboard reads the SHARED aggregates',
    /extern long long cbTokToday\(void\)/.test(dash) && /cbTokAll\(\)/.test(dash),
    'a dashboard with its own totals would disagree with the Windows board');
}

// --- the bar's layer and its (absent) drag -------------------------------------------
// KWin composites override-redirect windows in its TOP layer no matter which
// _NET_WM_STATE hints they carry (measured on Plasma 6.6, 2026-10-19: every
// override-redirect probe, with or without BELOW/DESKTOP/DOCK hints, painted over
// a raised terminal). The bar belongs at the LOWER layer - it must sit under
// normal windows - so it is a managed window with _NET_WM_STATE_BELOW, and the
// two properties that make a managed window behave like an unmanaged one
// (no decorations, no placement policy) must both stay set.
{
  const lx = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  check('linux: the bar is managed, not override-redirect',
    !/swa\.override_redirect\s*=\s*True/.test(lx) && !/CWOverrideRedirect/.test(lx),
    'override-redirect forces the top layer in KWin; a managed BELOW window is the only way under');
  check('linux: the bar asks for the BELOW layer',
    /_NET_WM_STATE_BELOW/.test(lx) && /_MOTIF_WM_HINTS/.test(lx),
    'BELOW puts it under normal windows; MOTIF removes the frame a managed window would get');
  check('linux: the bar never takes keyboard focus',
    /hints\.input = False/.test(lx) && /_NET_WM_USER_TIME/.test(lx),
    'a managed window that accepts focus would pull the keyboard off the terminal on map or click');
  // The chip shows the DAY, not all time: p_ui.c formats g_tokensToday (the
  // last day bucket, the same masked total the dashboard's Today card prints),
  // and the Linux bar's scan tick must feed cbTokToday() into its chip for the
  // same reason. The first Linux cut assigned cbTokAll() there, so the chip
  // read 1.02B while the board said Today 15.0M - the bar contradicting
  // itself about the one number the user reads as "what did I use today".
  check('linux: the token chip shows the day (cbTokToday), not the all-time total',
    /g_tokToday = cbTokToday\(\);/.test(lx) && !/g_tokToday = cbTokAll\(\)/.test(lx),
    'Windows formats g_tokensToday in the chip; the Linux port must mean the same number');
  const motion = /static void onMotion\(XMotionEvent \*e\) \{([\s\S]*?)\n\}/.exec(lx);
  check('linux: the bar is not draggable',
    !/g_dragging/.test(lx) && !/\bsavePos\b/.test(lx) && !/linux-bar\.json/.test(lx) &&
    !!motion && !/XMoveWindow|g_x\s*=|g_y\s*=/.test(motion[1]),
    'its position is derived from bar.align and bar.gap; a dragged bar breaks that contract');

  // the shape's middle band must be built from integer steps, not a truncating
  // float: (unsigned short)(h - 2*radius) floors 22.56 to 22, leaving one row
  // uncovered between the band and the bottom loop - a 1 px horizontal hole
  // through which raw wallpaper shows as a bright line across the bar.
  const shp = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'linux_shape.c'), 'utf8');
  check('linux: the shape covers every row of the bar',
    !/\(unsigned short\)fmax\(1\.0, [wh] - 2 \* radius\)/.test(shp) &&
    /\(unsigned short\)fmax\(1, h - 2 \* steps\)/.test(shp),
    'a truncating float leaves a 1 px gap the shape clips away; the line is wallpaper, not paint');

  // the CURSOR: a window with no cursor defined shows Xwayland's root cursor at
  // the raw XCURSOR_SIZE, while the desktop renders the same theme cursor SCALED
  // by the output factor - so the cursor visibly shrank whenever it crossed the
  // bar (the same symptom an Electron app had before it got Wayland fractional
  // scaling). The fix defines the theme cursor at base * scale, and the SIZE
  // must come from ONE definition shared by the bar, the menu grab and the
  // dashboard, or two of the three windows shrink while one does not.
  const lx2 = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  const menu2 = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'menu.c'), 'utf8');
  const dash2 = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'dash.c'), 'utf8');
  const svg2 = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'linux_svg.h'), 'utf8');
  const cursorSize = /cbCursorBaseSize\(\) \* cbCursorScale\(\)/;
  const cursorBase = /cursorBaseSize\(\) \* g_scale/;
  // Extract main()'s body so the assertion is about the CALL, not about a
  // helper that exists but is never invoked - a guard that passes on code
  // without the call is decoration, not a guard.
  const mainBody = (/int main\(int argc, char \*\*argv\) \{([\s\S]*)$/.exec(lx2) || [, ''])[1];
  check('linux: the bar defines its own cursor at the SCALED size',
    /XcursorLibraryLoadImage/.test(lx2) && /cursorsInit\(\);/.test(mainBody) &&
    cursorBase.test(lx2),
    'no cursor defined means the raw XCURSOR_SIZE root cursor, which shrinks against the desktop');
  check('linux: the cursor size comes from one shared definition',
    cursorBase.test(lx2) && /int cbCursorBaseSize\(void\) \{ return cursorBaseSize\(\); \}/.test(lx2) &&
    /double cbCursorScale\(void\) \{ return g_scale; \}/.test(lx2) &&
    cursorSize.test(menu2) && cursorSize.test(dash2) &&
    /cbCursorBaseSize/.test(svg2) && /cbCursorScale/.test(svg2),
    'three windows each guessing the size is how two of them shrink while one does not');
  // p_ui.c WM_SETCURSOR: chipClickable(chipAt(p)) picks IDC_HAND vs IDC_ARROW.
  // onMotion computes the same thing into `pill` (the hovered chip when it is
  // clickable, else -1) and hands THAT to cursorUpdate, so the hand appears on
  // exactly the chips a click does something on. The observable half of that
  // contract - hovering a chip shows its title, from ROOT coordinates - is
  // asserted in linux/tests/behaviour.sh, which runs the real bar.
  check('linux: the hand cursor follows the clickable chip like Windows',
    /loadCursor\("hand2"\)/.test(lx2) && /cursorUpdate\(pill >= 0\)/.test(lx2),
    'p_ui.c switches IDC_HAND/IDC_ARROW on WM_MOUSEMOVE; the Linux bar must mean the same thing');

  // the FONT SLANT: p_ui.c's CreateFontW passes lfItalic = FALSE, so Segoe
  // Print's lean lives in the GLYPHS and the port must ask cairo for the
  // UPRIGHT face. Asking for Italic makes cairo SYNTHESIZE an oblique for an
  // upright handwriting face, which reads nothing like Segoe Print - measured
  // against the board screenshots on 2026-10-26.
  check('linux: the bar text is upright, like the Windows font',
    /CAIRO_FONT_SLANT_NORMAL/.test(lx2) && !/CAIRO_FONT_SLANT_ITALIC/.test(lx2),
    'a synthesized italic does not look like the Segoe Print the config names');
  check('linux: the text is measured with the face it is painted with',
    (lx2.match(/CAIRO_FONT_SLANT_NORMAL/g) || []).length === 2,
    'measuring with a different slant than the paint makes the chip widths wrong');
  const dashU = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'dash.c'), 'utf8');
  check('linux: the dashboard draws the same upright face',
    /CAIRO_FONT_SLANT_NORMAL/.test(dashU) && !/CAIRO_FONT_SLANT_ITALIC/.test(dashU),
    'the board with a synthesized oblique reads nothing like the Windows board');

  // the subscription board (subs.c): its behaviour is proven by
  // linux/tests/behaviour.sh, which drives the real binary - the menu row opens
  // the board, its close button closes it, and a second activation toggles it
  // shut. Only the invariants a running window cannot show stay below.
  const subs = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'subs.c'), 'utf8');
  const tip = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'tooltip.c'), 'utf8');
  // the tooltip painted before it mapped, and a pre-map RENDER draw on a
  // 32-bit ARGB window never lands (measured on Xvfb: the mapped tip came up
  // black). The map must precede the paint in the same call.
  check('linux: the tooltip maps before it paints',
    /XMoveResizeWindow\(g_tip\.dpy, g_tip\.win, x, y, \(unsigned\)w, \(unsigned\)h\);\n\s*XMapRaised\(g_tip\.dpy, g_tip\.win\);\n\s*\/\/ paint/.test(tip),
    'the painted-then-mapped tip came up black: a pre-map RENDER draw on a 32-bit visual never lands');
  // the tip sits 6 px right and 16 px below the pointer, so the pointer's next
  // move lands on the tip itself; with no input shape the board below stops
  // hearing the pointer (the heat card froze the moment the pointer entered it)
  check('linux: the tooltip window is click-through (an empty INPUT shape)',
    /XFixesSetWindowShapeRegion\(g_tip\.dpy, g_tip\.win, ShapeInput, 0, 0, empty\)/.test(tip),
    'with no input shape the tip swallows the pointer next motion and the board below never hears it');

  // layout: the demo has TWO groups - left-pinned chips (tokens) and right-aligned
  // metrics, with an empty run between them. A single right-aligned loop packs every
  // chip against the right edge and reads as one block, which is the visual gap
  // that was reported against docs/img/bar-terminal.png.
  check('linux: the bar lays out both chip groups',
    /CHIP_LEFT/.test(lx) && /CHIP_RIGHT/.test(lx) &&
    /double xl = padL;/.test(lx) && /xr = g_w - padR;/.test(lx) &&
    /align != CHIP_LEFT\) continue;/.test(lx) && /align != CHIP_RIGHT\) continue;/.test(lx),
    'a single right-aligned loop ignores the pinned group and breaks demo parity');
  const dash = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'dash.c'), 'utf8');
  const main = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  const pa = sources.p_agg;
  const pt = sources.p_tokens;
  const cb = sources.chocobar;
  // The board is a MANAGED popup (v1.6.4): p_ui.c registers ChocobarDash as an
  // owned WS_POPUP - no taskbar button, no titlebar, HWND_TOP at open and
  // coverable afterwards - and on X only a MANAGED window can be coverable and
  // movable. An override-redirect board is composited in KWin's top layer and
  // nothing translates it: v1.6.3 shipped both defects (stuck on top, could
  // not be dragged). The popup properties now travel as WM-visible state
  // (skip-taskbar, skip-pager, motif no-decorations) written by the shared
  // helper both boards call; the WM_DELETE_WINDOW protocol they DO advertise
  // is checked separately below - a managed, focused board without it hands
  // the WM an XKillClient on the bar's shared connection.
  // Focus is separate: the boards take the X keyboard while they are up and
  // hand it back to the previous holder on close (dash.c/subs.c), the
  // take-and-restore linux/README.md documents.
  const shape = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'linux_shape.c'), 'utf8');
  check('linux: both boards are managed popups, not override-redirect (no titlebar, no dock entry, coverable)',
    /boardMakeManaged\(dpy, d->win/.test(dash) && /boardMakeManaged\(dpy, d->win/.test(subs) &&
    !/override_redirect = True/.test(dash) && !/override_redirect = True/.test(subs) &&
    !/CWOverrideRedirect/.test(dash) && !/CWOverrideRedirect/.test(subs) &&
    /_NET_WM_STATE_SKIP_TASKBAR/.test(shape) && /_NET_WM_STATE_SKIP_PAGER/.test(shape) &&
    /_MOTIF_WM_HINTS/.test(shape),
    'an OR board sits in the top layer and cannot be moved or covered; a decorated board or a dock entry is the other failure');
  // A managed board TAKES the keyboard, so the WM may offer to close it
  // (Alt+F4). Without WM_DELETE_WINDOW that close falls back to XKillClient,
  // and the boards share the bar's one Display connection - the whole bar
  // would die. The protocol must be advertised at the shared boundary AND
  // answered in both event loops (close like the X button).
  check('linux: both boards advertise and answer WM_DELETE_WINDOW (an XKillClient close would kill the bar)',
    /XSetWMProtocols/.test(shape) && /WM_DELETE_WINDOW/.test(shape) &&
    /case ClientMessage:/.test(dash) && /WM_DELETE_WINDOW/.test(dash) &&
    /case ClientMessage:/.test(subs) && /WM_DELETE_WINDOW/.test(subs),
    'a managed active window that answers no close protocol is killed by the WM, and the kill severs the shared connection');
  // The drag the managed board needs (Windows gets it free from WM_NCHITTEST
  // returning HTCAPTION): a Button1 press in the title band starts it, motion
  // re-applies the pointer offset, and the completing release must not also
  // fire the button under the pointer.
  check('linux: both boards drag from their title band',
    /d->dragDx = ev->xbutton\.x_root - d->x;/.test(dash) &&
    /d->dragDx = ev->xbutton\.x_root - d->x;/.test(subs) &&
    // the motion must move the STRUCT first, then the window: the fit and its
    // head clamp read d->x/d->y, so a window-only move leaves a stale position
    // that snaps the board back on the next content resize
    /d->x = ev->xmotion\.x_root - d->dragDx;/.test(dash) &&
    /d->x = ev->xmotion\.x_root - d->dragDx;/.test(subs) &&
    /XMoveWindow\(d->dpy, d->win, d->x, d->y\)/.test(dash) &&
    /XMoveWindow\(d->dpy, d->win, d->x, d->y\)/.test(subs),
    'a managed board is immovable without its own drag; Windows gets it from HTCAPTION');
  // The drag must hold a POINTER GRAB (menu.c's menuRun is the in-repo
  // precedent). Without it a fast drag outruns the async XMoveWindow, the
  // pointer crosses out of the board, the motion and the release go to
  // whatever window is under it - dragging stays 1 and the next hover
  // teleports the window to the stale grab offset with no button held.
  // Windows cannot reach that state: DefWindowProc's modal move loop captures
  // the pointer. The release must ungrab, and a close must ungrab too (a board
  // closed mid-drag would otherwise keep every event routed to it).
  for (const [name, src, closeFn] of [['dash.c', dash, 'dashClose'], ['subs.c', subs, 'subsClose']]) {
    check(`linux: ${name}'s drag grabs the pointer and every exit releases it`,
      /XGrabPointer\(d->dpy, d->win, True,\s*\n?\s*ButtonPressMask \| ButtonReleaseMask \| PointerMotionMask/.test(src) &&
      /if \(d->dragging\) \{\s*\n?\s*d->dragging = 0;\s*\n?\s*XUngrabPointer\(d->dpy, CurrentTime\);/.test(src) &&
      new RegExp(`void ${closeFn}\\(void\\) \\{[\\s\\S]{0,600}?XUngrabPointer\\(d->dpy, CurrentTime\\);`).test(src),
      'a drag without a grab can escape the board and leave dragging stuck on');
  }
  // The open-size clamp and the post-map all-desktops request are pinned by
  // the behaviour suite's WINDOW assertions (the board opens inside the
  // screen; the ClientMessage monitor sees the board's all-desktops request),
  // not by source text here: a regex passes on commented-out code.
  // The content-fit must NOT re-centre the board (v1.6.4): the user can drag
  // it now, and a fit that recentred would snap the window back to centre on
  // the next hover repaint. Windows' dashFitToContent keeps nx = dr.left,
  // ny = dr.top and clamps only the bottom edge, so the Linux fit must keep
  // the current position too and read the head the board is on NOW - the
  // boardCenterOnHead call (the open-time centre) belongs OUTSIDE the fit.
  for (const [fitFile, src] of [['dash.c', dash], ['subs.c', subs]]) {
    const fit = src.match(/(?:dashFitToContent|static int fitToContent)\(void\) \{[\s\S]*?\n\}/);
    check(`linux: ${fitFile}'s fit keeps the dragged position (no recentre)`,
      !!fit && fit[0].indexOf('boardCenterOnHead') < 0 &&
      fit[0].indexOf('XineramaQueryScreens') >= 0,
      'a fit that recentred would snap a dragged board back to centre on the next repaint');
    // and it moves the window ONLY when the height changes (p_ui.c:2684's
    // dashFitToContent contract): a position clamp applied on every hover
    // repaint would snap a board the user parked partly below the work area
    // straight back up
    check(`linux: ${fitFile}'s fit moves the window only when the height changes`,
      !!fit && /if \(d->h == want\) return 0;/.test(fit[0]) &&
      fit[0].indexOf('if (d->h == want) return 0;') < fit[0].indexOf('XMoveResizeWindow') &&
      !/XMoveWindow\(/.test(fit[0]),
      'a position-only clamp on every repaint would snap a dragged board back up');
  }
  // The OPEN path centres twice (v1.6.10): once on the config height, then
  // again on the height the content-fit settled on, still before the map.
  // The fit keeps the top edge, so the first centre alone put a short board
  // above the screen's middle and grew a long one straight down from there
  // (the subscription list growing was the report). The second centre must
  // sit AFTER the fit and BEFORE the resize that places the window.
  for (const [openFile, src] of [['dash.c', dash], ['subs.c', subs]]) {
    check(`linux: ${openFile} centres on the fitted height before it maps`,
      /paintAndFit\(d\);\n(?:[^\n]*\n){0,14}?\s*boardCenterOnHead\(dpy, screen, d->w, d->h, &d->x, &d->y\);\n\s*XMoveResizeWindow\(dpy, d->win, d->x, d->y, \(unsigned\)d->w, \(unsigned\)d->h\);/.test(src),
      'a board centred on the config height grows down from, or hangs above, the middle');
  }
  // One ink per key (v1.6.10): every app and model the named palette does not
  // cover gets a stable colour hashed from its own name - model rows hash the
  // LABEL, so one model keeps its ink across apps - and the share bar is a
  // wash of that colour rather than the pink pair.
  check('linux: every app and model has a colour of its own',
    /static Rgb3 keyColor\(const char \*key\)\s*\{/.test(dash) &&
    /return keyColor\(app\);/.test(dash) &&
    /Rgb3 dotc = keyColor\(modelLabels\[mi\]\);/.test(dash) &&
    /shareBar\(cr, d, x0 \+ 2, y \+ \(rowH - bh\) \/ 2\.0, bw, bh, dotc\);/.test(dash),
    'unnamed apps and models fell back to the dim grey blend');
  // A picked heatmap cell scopes BOTH tables to that day (v1.6.10): the rows
  // are the day's apps and models ranked by the day's usage, and the overflow
  // line counts only the models the day used - all time the store holds 60+
  // models, so an all-time count on a three-model day read "+60 more".
  check('linux: a picked day scopes both tables and the overflow count',
    /int scoped = d->daySel >= 0 && d->daySel < cbTokDayCount\(\);/.test(dash) &&
    /cbTokDayModelReqs\(d->daySel, i\) <= 0\) continue;/.test(dash) &&
    /"\+%d more models", mdlAll - mdlRows\)/.test(dash) &&
    !/g_modelCount - mdlRows/.test(dash),
    'the tables ranked by the day but counted the overflow over all time');
  // the day tables cover the models as well as the apps, and the model table
  // has room for every distinct model a long-lived store accumulates (64 was
  // measured too small: 73 distinct keys in one ledger)
  check('tokens: the day tables cover models too, and the model table holds 256',
    /#define DASH_MAX_MODELS 256/.test(pa) &&
    /g_dayModel\[DASH_MAX_DAYS\]\[DASH_MAX_MODELS\]/.test(pa) &&
    /long long cbTokDayModelSum\(int daysBack, int i\)/.test(pa) &&
    /long long cbTokDayAppSum\(int daysBack, int i\)/.test(pa),
    'a day-scoped model table needs per-day per-model buckets');
  // A store whose rows carry no model names it in a setting-change notice on
  // a non-record line: the notice is read on every line before the record
  // gate, the row takes its own model when it has one and the notice's
  // otherwise, and the cursor carries the selection across an appended read.
  // The setting's name defaults to Antigravity's; "" switches it off.
  check('tokens: a modelSetting notice names the model for rows without one',
    /tokModelNotice\(p, len, tk, curModel, \(int\)sizeof\(curModel\)\);\n\s*\/\/ the row's model[\s\S]{0,160}const char \*rmodel = r\.modelLen > 0 \? r\.model : curModel;/.test(pt) &&
    /if \(tk->modelSet && cur\) lstrcpynA\(cur->model, curModel, \(int\)sizeof\(cur->model\)\);/.test(pt) &&
    /snprintf\(ts->modelSetting, sizeof\(ts->modelSetting\), "Model Selection"\);/.test(cb),
    'Antigravity brain rows were credited to whatever model came before them');
  // fileName: a recursive walk admits only that base name. Antigravity keeps
  // every transcript four times and the unfiltered walk counted each response
  // four times; a file-spelled source admits exactly its own base name.
  check('tokens: fileName filters a walk, and a file-spelled source is its own filter',
    /wchar_t \*fileName;/.test(cb) && /jobjGet\(js, t, k, "fileName"\)/.test(cb) &&
    /const wchar_t \*fileName; \} TokKeys;/.test(pt) &&
    /if \(tk->fileName && lstrcmpiW\(fd\.cFileName, tk->fileName\) != 0\) continue;/.test(pt) &&
    /isFile = 1;\n\s*tk\.fileName = slash \+ 1;/.test(pt),
    "an unfiltered walk counted Antigravity's four copies of every response");
  // the board is driven by the bar's loop: one pump, two windows. A nested
  // event loop (dashRun's own while/XPending) froze the bar's clock for as
  // long as the board stayed open - Windows dispatches both windows from one
  // GetMessage loop and its WM_TIMER keeps ticking.
  check('linux: the dashboard is driven by the bar\'s loop, not a nested one',
    !/while \(XPending/.test(dash) && !/nanosleep/.test(dash) &&
    /int dashEvent\(XEvent \*ev\)/.test(dash) &&
    /ev\.xany\.window == dashWin\(\)/.test(main),
    'a dashboard with its own event loop stops the bar\'s clock while it is open');

  // a broken session-bus connection must be RELEASED, or the bar silently loses
  // bar.align 1 for the rest of its life after any KWin/session restart.
  const geom = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'geomdbus.c'), 'utf8');
  check('linux: a dead bus connection is unrefed',
    /closeConn\(/.test(geom) && /return -1;/.test(geom) &&
    !/dbus_connection_unref\(g_conn\); g_conn = NULL;/.test(
      geom.replace(/closeConn\(void\)[\s\S]*?\n\}/, '')),
    'polling an unrefed connection forever is how bar.align 1 dies permanently');
  check('linux: a failed add_match is fatal',
    /dbus_bus_add_match\(g_conn, rule, &err\);\s*\n\s*if \(dbus_error_is_set\(&err\)\) \{[\s\S]*?closeConn\(\);\s*\n\s*return 0;/.test(geom),
    'without the match rule no Report call is ever delivered, so success must not be a lie');

  // The heatmap's day alignment is asserted BEHAVIOURALLY, not by matching the
  // offset's source text: linux/tests/behaviour.sh drives the real bar's
  // pointer over its heatmap cells and checks the heat card's own placement
  // (and the tip it shows). A source regex would pass on a dead branch and
  // fail a behaviour-preserving rename.
}

// --- the subs port: one definition, one thread, one fetch ------------------------
// The subscription gauge came to Linux through the shared p_subs.c rather than
// a Linux-only copy. Four things could silently undo that: a front-end
// reimplementing the chip (drift), a second SubsWin definition (wrong bytes,
// believable numbers), a CloseHandle that waits for a thread (hang), and a
// label log line that overflows. Each is one line whose absence is invisible.
{
  const lsubs = fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_subs.c'), 'utf8');
  const lbuild = fs.readFileSync(path.join(__dirname, '..', 'linux', 'build.sh'), 'utf8');
  const lmain = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  check('subs: the Linux build compiles the SHARED p_subs.c',
    /native\/src\/p_subs\.c/.test(lbuild),
    'a Linux-only provider fetcher would drift from the Windows one');
  check('subs: the front-end does NOT copy the chip logic',
    !/subsChipPick|g_subsRotIdx/.test(lmain) && /cbSubsChipRotated/.test(lmain),
    'the pick/format/rotate logic lives once, in p_subs.c, behind cbSubs*');
  check('subs: SubsWin has ONE definition, shared through a header',
    /#include "subs_types.h"/.test(lsubs) &&
    !/^typedef struct \{ wchar_t label\[/m.test(lsubs),
    'a second struct definition reads the right field at the wrong offset');
  check('subs: the debug label line is bounded',
    /"\[wizbar\] subs\[%d\] %\.40ls plan=%\.16ls wins=%d stale=%d ::"/.test(lsubs),
    'an unbounded %ls of user text overflowed a 400-byte buffer (measured: 1530 bytes)');
  const ad = fs.readFileSync(path.join(__dirname, '..', 'macos', 'src', 'adapter.m'), 'utf8');
  // Extract the real body so the assertion is about THAT function, not about
  // whether some pthread_join appears elsewhere in the file.
  const chFn = (/static int closeThreadHandle\(HANDLE h\) \{([\s\S]*?)\n\}/.exec(ad) || [, ''])[1];
  check('subs: closing a thread handle does NOT join a running thread',
    /pthread_detach\(t->tid\)/.test(chFn) && !/\bfree\(t\)/.test(chFn),
    'CloseHandle must not wait: subsStart() closes the handle of a thread that runs forever, so a join deadlocked the bar before it opened its X display (measured: no window at all, process alive)');
}

// --- the gpu chip: a measured source, never a fabricated one -----------------------
// modules.gpu on an Intel iGPU needs the i915 PMU (perf_event_open on the
// *-busy counters). Three properties must hold: the chip hides rather than
// shows a fake 0% when the source is absent; the PMU permission comes from a
// CAP_PERFMON FILE CAPABILITY on the binary, not from weakening the global
// kernel.perf_event_paranoid; and the percentage is the same quantity Windows
// reports (sum of engine busy fractions, clamped 100).
{
  const pm = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'p_metrics_linux.c'), 'utf8');
  const rd = fs.readFileSync(path.join(__dirname, '..', 'linux', 'README.md'), 'utf8');
  check('linux: gpu hides on no source instead of showing 0%',
    /static int gpuPercent\(void\)/ .test(pm) && /return -1;/.test(pm),
    'a 0%% chip on a GPU with no readable counter is a fabricated reading');
  check('linux: gpu uses the i915 PMU busy counters',
    /perf_event_open/.test(pm) && /rcs0-busy/.test(pm) && /PERF_EVENT_IOC_ENABLE/.test(pm),
    'the engine-busy counter is the one unprivileged-free source that is a real measurement');
  check('linux: gpu permission is a file capability, not a global sysctl',
    /CAP_PERFMON/.test(pm) && /cap_perfmon\+ep/.test(rd) &&
    !/perf_event_paranoid/.test(pm.replace(/kernel\.perf_event_paranoid[^\n]*/g, '')),
    'weakening the whole machine to show one chip would be the wrong trade');
  check('linux: gpu sums engine fractions and clamps like Windows',
    /sum \+= 100\.0 \* \(double\)d \/ \(double\)wall/.test(pm) && /if \(sum > 100\) sum = 100;/.test(pm),
    'the Windows bar sums PDH per-engine utilisation and clamps at 100; the Linux chip must mean the same thing');
  check('linux: gpu counters stay open across ticks',
    /static GpuCounter g_gpuCtr\[GPU_ENGINES_MAX\]/.test(pm) && /g_gpuCtrN < 0\) g_gpuCtrN = gpuProbeI915\(\)/.test(pm),
    're-opening seven PMU events every second would cost the open price seven times per tick');
}

// The DESKTOP-SIDE BORDER. The bar is not draggable and takes no WM chrome, so
// part of its appearance is decided by the compositor. KDE's Rounded Corners
// effect (kwin4_effect_shapecorners) strokes a 1px black outline on every
// window it manages, INCLUDING inactive ones, painted OVER the client pixels.
// The bar paints its own hairline border in the theme divider colour, so that
// outline rides the border and shows as a continuous black line - the
// "broken border" report. Measured 2026-10-20: window row 0 composited
// (0,0,0) while the window's own pixel was alpha 154 border; unloading the
// effect restored (239,229,216). The effect's own exclusion list, keyed on
// window class, is the fix, and the bar must apply it itself at startup or
// every fresh install shows the defect until the user edits kwinrc by hand.
{
  const lx2 = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  const sh = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'selfheal.c'), 'utf8');
  const shh = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'selfheal.h'), 'utf8');
  const selfMainBody = (/int main\(int argc, char \*\*argv\) \{([\s\S]*)$/.exec(lx2) || [, ''])[1];
  check('linux: the bar excludes itself from the KDE rounded-corners effect',
    /cbKwinSelfHeal\(void\);/.test(shh) && /int cbKwinSelfHeal\(void\)/.test(sh) &&
    /\[Round-Corners\]/.test(sh) && /"chocobar"/.test(sh) &&
    /cbKwinSelfHeal\(\);/.test(selfMainBody),
    'without the exclusion the effect strokes black over the bar border on every start');
  check('linux: the self-heal appends its class instead of rewriting kwinrc',
    /hasClass\(val, valLen\)/.test(sh) && /out\[head\+\+\] = ',';/.test(sh) &&
    /memcpy\(out \+ head, val, valLen\);/.test(sh) &&
    /st\.st_uid != getuid\(\)/.test(sh),
    'rewriting kwinrc wholesale would drop the user other keys; appending one class keeps them');
  // MEASURED 2026-11-25: the old editor copied everything EXCEPT the old value
  // (Exclusions=alpha,beta came back as Exclusions=,chocobar), took a key that
  // merely starts with Exclusions and a group name quoted in a comment for the
  // real ones, and handed snprintf a bound past its buffer - an abort under
  // fortify on a kwinrc with no Exclusions key. The whole-value test, the
  // whole-word key match, the line-anchored group search and the rename are
  // each load-bearing; linux/tests/selfheal_check.c holds the behaviour, this
  // holds the shape.
  check('linux: the self-heal keeps the old value, matches the whole key and replaces kwinrc atomically',
    /static char \*exclValue\(char \*p, char \*lineEnd\)/.test(sh) &&
    /\(q < lineEnd && \*q == '='\) \? q \+ 1 : NULL/.test(sh) &&
    /static char \*findGroup\(const char \*buf\)/.test(sh) &&
    /char \*grp = findGroup\(buf\);/.test(sh) &&
    /rename\(tmp, path\) != 0/.test(sh) &&
    /O_WRONLY \| O_CREAT \| O_EXCL, mode\)/.test(sh) &&
    /if \(memchr\(buf, 0, \(size_t\)n\)\) \{ free\(buf\); return 0; \}/.test(sh),
    'a truncated kwinrc or a wiped exclusion list is the user\'s window manager config');
  // The replace renames a new file over the old one, which over a SYMLINK
  // swaps the link for a plain file: a dotfiles manager that keeps kwinrc as a
  // link would find its link gone after the first edit.
  check('linux: the self-heal keeps a symlinked kwinrc a link',
    /if \(!realpath\(link, path\)\) return 0;/.test(sh) &&
    /char link\[1024\], path\[PATH_MAX\];/.test(sh) &&
    /if \(stat\(link, &st\) != 0\) return 0;/.test(sh),
    'a kwinrc the user keeps as a link must not be replaced by a plain file, and realpath under fortify aborts over a buffer shorter than PATH_MAX');
}

// --- follow toggle, static rect, dashboard switching, and Antigravity endpoint ---
{
  const cf = fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'chocobar.c'), 'utf8');
  const lx = fs.readFileSync(path.join(__dirname, '..', 'linux', 'src', 'main.c'), 'utf8');
  const ps = fs.readFileSync(path.join(__dirname, '..', 'native', 'src', 'p_subs.c'), 'utf8');
  check('config: bar.follow and static bar.x/y/width are parsed',
    /c->barFollow\s*=/.test(cf) && /jobjGet\(js, t, bar, "x"\)/.test(cf) &&
    /jobjGet\(js, t, bar, "y"\)/.test(cf) && /jobjGet\(js, t, bar, "width"\)/.test(cf),
    'follow:false lets the bar sit at a fixed x/y/width/height');
  check('linux: switching dashboards closes the old one and queues the other',
    /static void toggleDashboard\(int kind\)/.test(lx) &&
    /if \(subsWin\(\) != None\) \{ subsClose\(\); paint\(\); \}\s*\n\s*g_dashPending = 1;/.test(lx) &&
    /if \(dashWin\(\) != None\) \{ dashClose\(\); paint\(\); \}\s*\n\s*g_dashPending = 2;/.test(lx),
    'clicking the other dashboard chip or menu item must switch immediately instead of only closing');
  check('subs: antigravity queries the daily sandbox host before prod',
    /L"daily-cloudcode-pa\.sandbox\.googleapis\.com",\s*\n\s*L"daily-cloudcode-pa\.googleapis\.com",\s*\n\s*L"cloudcode-pa\.googleapis\.com"/.test(ps),
    'Antigravity IDE quota lives on daily-cloudcode-pa.sandbox; querying cloudcode-pa first returned stale 100%/97%');
  check('subs: subsIsoToMs shifts Jan/Feb back a year (days_from_civil)',
    /static long long subsIsoToMs[\s\S]{0,900}if \(mo <= 2\) y--;\s*\n\s*long long era =/.test(ps),
    'without y -= (mo <= 2), every January and February reset timestamp lands 365/366 days in the future');
}

console.log(failures === 0 ? 'All portable checks passed.' : `FAILURES: ${failures}`);
process.exit(failures === 0 ? 0 : 1);
