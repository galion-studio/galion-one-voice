// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
// Right-hand log. Reads /health, the page's /v1/dot poll, in-page VAD, and /turns.jsonl.

(function () {
  "use strict";
  var desk = document.getElementById("desk");
  var tab = document.getElementById("desk-tab");
  var healthEl = document.getElementById("desk-health");
  var healthRaw = document.getElementById("desk-health-raw");
  var dotEl = document.getElementById("desk-dot");
  var dotRaw = document.getElementById("desk-dot-raw");
  var vadEl = document.getElementById("desk-vad");
  var turnsNote = document.getElementById("desk-turns-note");
  var turnsList = document.getElementById("desk-turns");
  var turnsRaw = document.getElementById("desk-turns-raw");
  if (!desk || !tab) return;

  var timer = 0;

  function open() {
    return desk.getAttribute("data-open") === "1";
  }

  function setOpen(on) {
    desk.setAttribute("data-open", on ? "1" : "0");
    tab.setAttribute("aria-expanded", on ? "true" : "false");
    tab.textContent = on ? "Hide" : "Log";
    try { sessionStorage.setItem("galion-desk-open", on ? "1" : "0"); } catch (e) {}
    if (on) refresh();
    else if (timer) { clearInterval(timer); timer = 0; }
  }

  tab.addEventListener("click", function (e) {
    e.preventDefault();
    e.stopPropagation();
    setOpen(!open());
  });

  function part(health, name) {
    var list = health && Array.isArray(health.optional) ? health.optional : [];
    for (var i = 0; i < list.length; i++) {
      if (list[i] && list[i].part === name) return list[i].state || "";
    }
    return "";
  }

  function paintHealth(h) {
    if (!healthEl) return;
    if (!h) { healthEl.textContent = "not measured"; return; }
    var barge = part(h, "barge_ear");
    var bits = [
      h.ok === true ? "ok" : "not ok",
      "duplex " + (h.duplex === true ? "on" : "off"),
      "vad " + (h.vad || "—") + (h.vad_ready === false ? " not ready" : ""),
      "asr " + (h.asr || "—"),
      "mouth " + (h.mouth || "—")
    ];
    if (barge) bits.push("barge ear " + barge);
    healthEl.textContent = bits.join(" · ");
    if (healthRaw) healthRaw.textContent = JSON.stringify(h, null, 2);
  }

  function paintDot() {
    var snap = window.GALION_DESK || {};
    var d = snap.dot;
    if (!dotEl) return;
    if (!d) { dotEl.textContent = "not measured"; return; }
    var vad = d.vad || {};
    var level = typeof d.level === "number" ? d.level.toFixed(2) : "not measured";
    var reply = d.reply && d.reply.id ? " · reply " + d.reply.id : "";
    dotEl.textContent = (d.mode || "—") + " · level " + level
      + " · vad " + (vad.backend || "—") + (vad.ready === false ? " not ready" : "")
      + reply;
    if (dotRaw) dotRaw.textContent = JSON.stringify(d, null, 2);
  }

  function paintVad() {
    if (!vadEl) return;
    var snap = window.GALION_DESK || {};
    var vad = snap.vad;
    if (!vad) { vadEl.textContent = "not measured"; return; }
    if (vad.mic !== "on") {
      vadEl.textContent = "mic " + (vad.mic || "off")
        + (vad.backend ? " · " + vad.backend + (vad.ready ? "" : " not ready") : "");
      return;
    }
    vadEl.textContent = (vad.speech ? "speech" : "quiet")
      + " · rms " + vad.rms
      + " · floor " + vad.floor
      + (vad.speech ? " · " + vad.speechMs + " ms" : " · quiet " + vad.quietMs + " ms")
      + (vad.backend ? " · " + vad.backend + (vad.ready ? "" : " not ready") : "");
  }

  function brief(line) {
    try {
      var j = JSON.parse(line);
      var bits = [];
      if (j.kind) bits.push(String(j.kind));
      if (typeof j.heard === "string" && j.heard) bits.push(j.heard);
      else if (typeof j.text === "string" && j.text) bits.push(j.text);
      if (typeof j.reason === "string" && j.reason) bits.push(j.reason);
      return bits.length ? bits.join(" · ") : line;
    } catch (e) {
      return line;
    }
  }

  function paintTurns(text, status) {
    if (!turnsList || !turnsNote) return;
    turnsList.replaceChildren();
    if (status !== 200) {
      turnsNote.textContent = "ui/turns.jsonl is not served (" + status + "). The list above is this page.";
      if (turnsRaw) turnsRaw.textContent = "";
      return;
    }
    var raw = String(text || "");
    var cut = raw.length > 65536;
    var body = cut ? raw.slice(-65536) : raw;
    var lines = body.split("\n").filter(function (line) { return line.trim(); });
    var tail = lines.slice(-8);
    turnsNote.textContent = tail.length
      ? ((cut ? "tail · " : "") + lines.length + " lines, last " + tail.length)
      : "empty";
    for (var i = 0; i < tail.length; i++) {
      var li = document.createElement("li");
      li.textContent = brief(tail[i]);
      turnsList.appendChild(li);
    }
    if (turnsRaw) turnsRaw.textContent = tail.join("\n");
  }

  function refresh() {
    if (!open()) return;
    paintDot();
    paintVad();
    fetch("/health", { cache: "no-store" })
      .then(function (r) { return r.ok ? r.json() : null; })
      .then(paintHealth)
      .catch(function () { paintHealth(null); });
    fetch("/turns.jsonl", { cache: "no-store" })
      .then(function (r) { return r.text().then(function (text) { return { status: r.status, text: text }; }); })
      .then(function (got) { paintTurns(got.text, got.status); })
      .catch(function () { paintTurns("", 0); });
    if (!timer) timer = setInterval(refresh, 2000);
  }

  setInterval(function () {
    if (open()) { paintDot(); paintVad(); }
  }, 400);

  try {
    if (sessionStorage.getItem("galion-desk-open") === "1") setOpen(true);
  } catch (e) {}
})();
