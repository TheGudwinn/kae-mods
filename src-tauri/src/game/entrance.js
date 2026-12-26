// Kae Mods: entrance. Shows the player's own picture when their ultimate is used.
// Reads only what the match interface already shows; presses nothing and sends nothing.
(function () {
  "use strict";
  var SHOWS = /*SHOWS*/{};
  var STATES = ["cooling_down", "channeling", "toggled_on", "mode_active", "active", "not_trained", "ability_not_ready", "not_enough_energy", "inCooldown", "on_cooldown"];
  // the ability was just used when one of these appears on it
  var USED = ["cooling_down", "on_cooldown", "inCooldown", "channeling", "toggled_on", "mode_active"];

  var ctx = $.GetContextPanel();
  var ready = null, seen = "", told = "", lines = 0, errors = 0;
  var me = 1 + Math.floor(Math.random() * 1000000000);

  function log(what) { if (lines++ < 80) $.Msg("[KaeEntrance] " + what + "\n"); }
  function top() { var p = ctx; for (var i = 0; i < 64; i++) { var up = p.GetParent(); if (!up) break; p = up; } return p; }
  function byClass(p, c) { return (p && p.FindChildrenWithClassTraverse(c)) || []; }
  function has(p, c) { return p.BHasClass(c) || byClass(p, c).length > 0; }

  // the player's own card in the bar at the top of the match
  function hero(root) {
    var l = byClass(root, "LocalPlayer");
    for (var i = 0; i < l.length; i++) {
      var badge = l[i].FindChildTraverse("HeroBadge"), id = badge && Number(badge.heroid);
      if (id > 0) return id;
    }
    return 0;
  }

  function ultimate(root) {
    var bar = root.FindChildTraverse("hud_signature");
    if (!bar) return null;
    var slot = bar.FindChildTraverse("slot_signature_4");
    if (slot) return slot;
    var list = bar.FindChildTraverse("abilities");
    return list && list.GetChildCount() > 3 ? list.GetChild(3) : null;
  }

  function layer(box, image) {
    var img = $.CreatePanel("Image", box, "");
    img.style.width = "1920px";
    img.style.height = "1080px";
    img.style.horizontalAlign = "center";
    img.style.verticalAlign = "center";
    img.SetImage("s2r://panorama/images/kae/" + image + "_png.vtex");
    return img;
  }

  // where each layer comes from, per motion: [transform, scale]
  var FROM = {
    fly: { back: ["translateY(0px)", 1], figure: ["translateX(-900px)", 1], title: ["translateX(900px)", 1] },
    slam: { back: ["translateY(0px)", 1.15], figure: ["translateY(0px)", 1.7], title: ["translateY(0px)", 2.2] },
    rise: { back: ["translateY(160px)", 1], figure: ["translateY(700px)", 1], title: ["translateY(260px)", 1] },
    fade: { back: ["translateY(0px)", 1], figure: ["translateY(0px)", 1], title: ["translateY(0px)", 1] }
  };

  function play(root, show) {
    var old = root.FindChildTraverse("KaeEntrance");
    if (old) old.DeleteAsync(0);
    var box = $.CreatePanel("Panel", root, "KaeEntrance");
    box.hittest = false;
    box.hittestchildren = false;
    box.style.width = "100%";
    box.style.height = "100%";
    box.style.zIndex = "900";
    var from = FROM[show.motion] || FROM.fade;
    var parts = [["back", 0], ["figure", 0.06], ["title", 0.16]].map(function (p) {
      var img = layer(box, show.images[p[0]]);
      img.style.opacity = "0";
      img.style.transform = from[p[0]][0];
      img.style.preTransformScale2d = String(from[p[0]][1]);
      return { img: img, delay: p[1] };
    });
    $.Schedule(0.05, function () {
      parts.forEach(function (p) {
        if (!p.img.IsValid()) return;
        var t = "0.32s ease-out " + p.delay + "s";
        p.img.style.transition = "opacity " + t + ", transform " + t + ", pre-transform-scale2d " + t;
        p.img.style.opacity = "1";
        p.img.style.transform = "translateY(0px)";
        p.img.style.preTransformScale2d = "1";
      });
    });
    if (show.sound && typeof PlayUISoundEvent === "function") PlayUISoundEvent(show.sound);
    $.Schedule(show.seconds, function () {
      if (!box.IsValid()) return;
      box.style.transition = "opacity 0.3s ease-in 0s";
      box.style.opacity = "0";
      box.DeleteAsync(0.4);
    });
  }

  function tick() {
    if (!ctx || !ctx.IsValid()) return;
    var next = 0.1;
    try {
      var root = top(), slot = ultimate(root);
      // the script is in every copy of the ability bar layout: one of them does the watching
      var now_s = Math.floor(Date.now() / 1000) % 1000000000;
      var owner = root.GetAttributeInt("kae_owner", 0), beat = root.GetAttributeInt("kae_beat", 0);
      if (owner !== me && Math.abs(now_s - beat) < 5) {
        next = 2;
      } else {
        root.SetAttributeInt("kae_owner", me);
        root.SetAttributeInt("kae_beat", now_s);
        // in the testing range there may be no bar of players to tell the hero by: a single entrance is shown there
        var only = Object.keys(SHOWS);
        var id = slot ? hero(root) || (only.length === 1 ? Number(only[0]) : 0) : 0, show = SHOWS[id];
        if (!slot || !show) {
          next = 1;
          ready = null;
          var why = !slot ? "no ultimate panel" : "no entrance for hero " + id;
          if (why !== told) { told = why; log(why); }
        } else {
          var now = STATES.filter(function (c) { return has(slot, c); }).join(" ");
          if (now !== seen) { seen = now; log("hero " + id + " ultimate: " + (now || "no state")); }
          var used = USED.some(function (c) { return has(slot, c); });
          if (has(slot, "not_trained")) ready = null;
          else {
            if (ready === true && used) { log("play"); play(root, show); }
            ready = !used;
          }
        }
      }
    } catch (e) {
      next = 2;
      if (++errors <= 5) log("error " + e);
      if (errors > 50) return;
    }
    $.Schedule(next, tick);
  }

  log("loaded v1");
  $.Schedule(1, tick);
})();
