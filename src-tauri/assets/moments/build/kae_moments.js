// Kae Mods: moments. Reads only what the match interface already shows and writes it to the game log.
(function () {
  "use strict";
  var ctx = $.GetContextPanel();
  var host = (ctx && (ctx.paneltype || ctx.id)) || "?";
  var me = null, last = "", lastDead = null, waiting = true, errors = 0, pending = [];

  function log(what) { $.Msg("[KaeMods] " + host + " " + what + "\n"); }
  function top() { var p = ctx; for (var i = 0; i < 64; i++) { var up = p.GetParent(); if (!up) break; p = up; } return p; }
  function byClass(p, c) { return (p && p.FindChildrenWithClassTraverse(c)) || []; }
  function textOf(p, c) { var l = byClass(p, c); for (var i = 0; i < l.length; i++) { if (typeof l[i].text === "string") return l[i].text; } return "-"; }
  function clock(root) { var l = root.FindChildTraverse("GameTime"); return (l && l.text) || "-"; }

  // the player's own card in the bar at the top of the match
  function own(root) {
    if (me && me.IsValid() && me.BHasClass("LocalPlayer")) return me;
    var l = byClass(root, "LocalPlayer");
    for (var i = 0; i < l.length; i++) { if (byClass(l[i], "kills").length && byClass(l[i], "deaths").length) return (me = l[i]); }
    return (me = null);
  }

  // Names never get to the log, only a number made of them: the app makes the same number of the player's own name.
  function mark(s) {
    s = (s || "").trim();
    if (!s || s === "-") return 0;
    var h = 0x811c9dc5;
    for (var i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193) >>> 0;
    return h;
  }
  function inside(p, out) { for (var i = 0, n = p.GetChildCount(); i < n; i++) { var c = p.GetChild(i); out.push(c); inside(c, out); } return out; }
  function hero(p) { var h = p && Number(p.heroid); return h > 0 ? h : 0; }
  function people(box) {
    var l = box ? inside(box, []) : [], names = [], heroes = [];
    for (var i = 0; i < l.length; i++) {
      var m = l[i].BHasClass("personaName") ? mark(l[i].text) : 0, h = hero(l[i]);
      if (m) names.push(m);
      if (h) heroes.push(h);
    }
    return { names: names, heroes: heroes };
  }

  // The feed is right at once, while the score in the card changes only when the table is opened.
  // An entry gets its names a moment after it appears, so it waits for them, two seconds at most.
  function feed(root, card) {
    var f = root.FindChildTraverse("EventFeed");
    for (var i = 0, n = f ? f.GetChildCount() : 0; i < n; i++) {
      var e = f.GetChild(i);
      if (e.BHasClass("kae_seen") || !e.GetChildCount()) continue;
      e.AddClass("kae_seen");
      pending.push({ e: e, t: Date.now(), clock: clock(root), looks: 0 });
    }
    pending = pending.filter(function (x) {
      if (!x.e.IsValid()) return false;
      x.looks++;
      var k = people(x.e.FindChildTraverse("KillerContainer"));
      if (x.looks < 2 || (!k.names.length && x.looks < 8)) return true;
      if (x.e.BHasClass("enemyDied") || byClass(x.e, "enemyDied").length) {
        var a = people(x.e.FindChildTraverse("AssistsContainer"));
        log("enemy clock=" + x.clock + " k=" + k.names + " kh=" + k.heroes + " a=" + a.names + " ah=" + a.heroes + " m=" + mark(textOf(card, "PlayerName")) + " mh=" + hero(card.FindChildTraverse("HeroBadge")) + " t=" + x.t);
      }
      x.e.AddClass("kae_done");
      return false;
    });
    // true while an entry waits, here or in another panel with this script: the score is told after the feed, or a kill would count twice
    for (var j = 0; j < n; j++) { var c = f.GetChild(j); if (c.BHasClass("kae_seen") && !c.BHasClass("kae_done")) return true; }
    return false;
  }

  function tick() {
    if (!ctx || !ctx.IsValid()) return;
    var next = 0.25;
    try {
      var root = top(), p = own(root);
      if (!p) {
        next = 2;
        if (!waiting) { waiting = true; last = ""; lastDead = null; pending = []; log("end"); }
      } else {
        if (waiting) { waiting = false; log("start clock=" + clock(root)); }
        var busy = feed(root, p);
        var kda = textOf(p, "kills") + "/" + textOf(p, "deaths") + "/" + textOf(p, "assists");
        if (kda !== last && !busy) { var mark = "kae_kda_" + kda.replace(/\//g, "_"); if (!p.BHasClass(mark)) { p.AddClass(mark); log("kda " + (last || "none") + " -> " + kda + " clock=" + clock(root) + " t=" + Date.now()); } last = kda; }
        var dead = p.BHasClass("Dead");
        if (dead !== lastDead) { if (lastDead !== null && dead !== p.BHasClass("kae_dead")) { p.SetHasClass("kae_dead", dead); log((dead ? "dead" : "alive") + " clock=" + clock(root) + " t=" + Date.now()); } lastDead = dead; }
      }
    } catch (e) {
      next = 2;
      if (++errors <= 5) log("error " + e);
      if (errors > 50) return;
    }
    $.Schedule(next, tick);
  }

  log("loaded v5");
  $.Schedule(1, tick);
})();
