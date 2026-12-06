// linux/src/geomwatch.js - the KWin side of "as long as the terminal".
//
// WHY THIS EXISTS
// A Wayland compositor does not let an application position itself relative to
// another window, and an X11 client cannot see Wayland-native windows at all, so
// the bar cannot discover its target window's geometry on its own. KWin CAN: its
// scripting API exposes every window's frameGeometry. This script is the bridge -
// it watches the active window and calls the bar over D-Bus. Nothing is drawn
// here.
//
// It is installed and started by the bar itself (chocobar-linux --install-geometry)
// and unloaded when that is asked for; KWin loads scripts from
// ~/.local/share/kwin/scripts/<name>/contents/code/main.js, and the bar writes
// this file there.
//
// HOW IT REPORTS
// A KWin script is sandboxed: QFile and QIODevice are undefined inside it
// (measured), so it cannot write a file. callDBus IS available, so the geometry
// leaves as a D-Bus method call on the session bus:
//     interface org.chocobar.Geom, method Report
//     (s class, i width, i x, i y, i screenWidth, s title) -> (s filterClass, s filterTitle)
// in LOGICAL pixels (KWin's coordinate space; the bar scales to device pixels).
// The bar replies with the configured terminal.className and terminal.title filter
// so this script follows whichever window class/title the user chooses.
//
// A target window that is not the active window still counts if it was the last
// one: switching to a browser and back would otherwise make the bar jump to
// centre and back, which reads as a flicker. The last matched geometry is
// therefore kept and only replaced by a newer matching window's.

// what counts as "the terminal" when terminal.className is empty.
var TERMINAL = /^(kitty|konsole|alacritty|foot|wezterm|org\.wezfurlong\.wezterm|ghostty|com\.mitchellh\.ghostty|xterm|urxvt|rxvt|st|terminator|tilix|gnome-terminal-server|org\.gnome\.Terminal|xfce4-terminal|lxterminal|qterminal|cool-retro-term|contour|blackbox|warp-terminal)$/i;

var filterClass = "";
var filterTitle = "";
var lastLine = "";
var lastPublish = 0;

function matchesClass(cls) {
    if (!cls) return false;
    if (!filterClass) return TERMINAL.test(cls);
    var lower = cls.toLowerCase();
    var parts = filterClass.split(",");
    for (var i = 0; i < parts.length; i++) {
        var tok = parts[i].trim().toLowerCase();
        if (tok && lower === tok) return true;
    }
    return false;
}

function matchesTitle(title) {
    if (!filterTitle) return true;
    return String(title || "").toLowerCase().indexOf(filterTitle.toLowerCase()) >= 0;
}

function describe(w) {
    if (!w) return null;
    // skip our own bar and any other override-redirect/desktop window
    if (w.dock || w.desktopWindow || w.notification || w.onScreenDisplay) return null;
    var g = w.frameGeometry;
    if (!g || !g.width) return null;
    return {
        cls: w.resourceClass || w.resourceName || "",
        title: String(w.caption || ""),
        w: Math.round(g.width),
        x: Math.round(g.x),
        y: Math.round(g.y)
    };
}

function screenWidth() {
    try {
        var s = workspace.activeScreen;
        if (s && s.geometry) return Math.round(s.geometry.width);
    } catch (e) {}
    return 0;
}

function scanAny() {
    var a = workspace.activeWindow;
    if (consider(a)) return true;
    var all = workspace.windowList();
    for (var i = 0; i < all.length && i < 64; i++) {
        if (consider(all[i])) return true;
    }
    return false;
}

function applyFilterReply(fc, ft) {
    var nc = (typeof fc === "string") ? fc : "";
    var nt = (typeof ft === "string") ? ft : "";
    if (nc === filterClass && nt === filterTitle) return;
    filterClass = nc;
    filterTitle = nt;
    lastLine = "";
    scanAny();
}

function sendReport(cls, w, x, y, sw, title) {
    try {
        callDBus("org.chocobar.Geom", "/ChocobarGeom", "org.chocobar.Geom", "Report",
                 cls, w, x, y, sw, title, applyFilterReply);
    } catch (e) {}
}

function publish(info) {
    if (!info) return;
    var sw = screenWidth();
    var line = info.cls + "|" + info.w + "|" + info.x + "|" + info.y + "|" + sw + "|" + info.title;
    if (line === lastLine) return;   // only report changes
    lastLine = line;
    lastPublish = Date.now();
    sendReport(info.cls, info.w, info.x, info.y, sw, info.title);
}

function consider(w) {
    var info = describe(w);
    if (!info) return false;
    if (!matchesClass(info.cls)) return false;
    if (!matchesTitle(info.title)) return false;
    publish(info);
    return true;
}

// Poll rather than hook: KWin's frameGeometryChanged fires for every drag frame of
// every window, and this only needs to be current within a tick. 250 ms is well
// under the bar's own 1 s repaint and costs nothing measurable in KWin.
var timer = new QTimer();
timer.interval = 250;
timer.timeout.connect(function () {
    var active = workspace.activeWindow;
    if (active && consider(active)) { /* matching window is focused: use it */ }
    else if (!lastLine) {
        var all = workspace.windowList();
        for (var i = 0; i < all.length && i < 64; i++) {
            if (consider(all[i])) break;
        }
    }
    // Re-announce every few seconds even when nothing changed: the bar may have
    // restarted, missed the last signal, or updated its target filter.
    var now = Date.now();
    if (now - lastPublish > 3000) {
        lastPublish = now;
        if (lastLine) {
            var parts = lastLine.split("|");
            var title = parts.slice(5).join("|");
            sendReport(parts[0], parseInt(parts[1]), parseInt(parts[2]), parseInt(parts[3]), parseInt(parts[4]), title);
        } else {
            try {
                callDBus("org.chocobar.Geom", "/ChocobarGeom", "org.chocobar.Geom", "GetFilter", applyFilterReply);
            } catch (e) {}
        }
    }
});

// Ask the bar for the current filter and publish once immediately so the bar
// has geometry before its first tick.
try {
    callDBus("org.chocobar.Geom", "/ChocobarGeom", "org.chocobar.Geom", "GetFilter", applyFilterReply);
} catch (e) {}
scanAny();
timer.start();
