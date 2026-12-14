// Kesteral Setup: one small box that installs, updates or removes the app.
(function () {
  "use strict";
  var invoke = window.__TAURI__.core.invoke;
  var listen = window.__TAURI__.event.listen;
  var screen = document.getElementById("screen");
  var closeBtn = document.getElementById("close");
  var info = null;
  var dir = "";
  var busy = false;

  function esc(s) {
    return String(s).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }

  function show(html) {
    screen.innerHTML = html;
    screen.style.animation = "none";
    void screen.offsetWidth;
    screen.style.animation = "";
    var first = screen.querySelector("[autofocus]");
    if (first) first.focus();
  }

  function on(id, fn) {
    var el = document.getElementById(id);
    if (el) el.addEventListener("click", fn);
  }

  function setBusy(b) {
    busy = b;
    closeBtn.disabled = b;
  }

  function quit() {
    if (!busy) invoke("quit");
  }

  var CHECK = '<span class="done-mark"><svg viewBox="0 0 24 24"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg></span>';

  function errorBox(msg) {
    return msg ? '<div class="error" role="alert">' + esc(msg) + "</div>" : "";
  }

  // ---------- Install / update ----------

  function installScreen(error) {
    var update = info.mode === "update";
    var title = update ? "Update Kesteral" : "Install Kesteral";
    var where = update
      ? '<dl class="facts"><dt>Installed</dt><dd>' + esc(info.installedVersion || "older version") +
        "</dd><dt>New</dt><dd>" + esc(info.version) + "</dd><dt>Folder</dt><dd title=\"" + esc(dir) + "\">" +
        esc(dir) + "</dd></dl>"
      : '<div class="label">Install to</div>' +
        '<div class="path-row"><div class="path" title="' + esc(dir) + '">' + esc(dir) + "</div>" +
        '<button class="btn" id="change">Change</button></div>';
    show(
      "<h1>" + title + "</h1>" + errorBox(error) + where +
        '<label class="check"><input type="checkbox" id="desktop" checked /> Add to desktop</label>' +
        '<label class="check"><input type="checkbox" id="startmenu" checked /> Add to Start menu</label>' +
        '<div class="foot"><button class="btn" id="cancel">Cancel</button>' +
        '<button class="btn primary" id="go" autofocus>' + (update ? "Update" : "Install") + "</button></div>"
    );
    on("cancel", quit);
    on("change", function () {
      invoke("pick_folder").then(function (picked) {
        if (picked) {
          dir = picked;
          installScreen();
        }
      });
    });
    on("go", function () {
      var desktop = document.getElementById("desktop").checked;
      var startMenu = document.getElementById("startmenu").checked;
      progressScreen(update ? "Updating" : "Installing");
      setBusy(true);
      invoke("run_install", { dir: dir, desktop: desktop, startMenu: startMenu })
        .then(function (exe) {
          setBusy(false);
          doneScreen(exe, update);
        })
        .catch(function (e) {
          setBusy(false);
          installScreen(String(e));
        });
    });
  }

  function progressScreen(title) {
    show(
      "<h1>" + esc(title) + "…</h1>" +
        '<div class="progress" id="progress" role="progressbar" aria-label="' + esc(title) + '" aria-valuemin="0" aria-valuemax="100" aria-valuenow="0">' +
        '<span id="bar"></span></div><div class="status" id="status" aria-live="polite">Starting</div>'
    );
  }

  listen("progress", function (e) {
    var bar = document.getElementById("bar");
    var status = document.getElementById("status");
    var progress = document.getElementById("progress");
    if (bar) bar.style.width = e.payload.pct + "%";
    if (progress) progress.setAttribute("aria-valuenow", String(Math.round(e.payload.pct)));
    if (status) status.textContent = e.payload.text;
  });

  function doneScreen(exe, update) {
    show(
      CHECK + "<h1>" + (update ? "Kesteral is up to date" : "Kesteral is installed") + "</h1>" +
        '<div class="foot"><button class="btn" id="close2">Close</button>' +
        '<button class="btn primary" id="open" autofocus>Open Kesteral</button></div>'
    );
    on("close2", quit);
    on("open", function () {
      invoke("launch", { exe: exe }).then(quit).catch(function (e) {
        installScreen(String(e));
      });
    });
  }

  // ---------- Remove ----------

  function uninstallScreen(error) {
    show(
      "<h1>Remove Kesteral</h1>" + errorBox(error) +
        '<dl class="facts"><dt>Version</dt><dd>' + esc(info.installedVersion || "") + "</dd>" +
        '<dt>Folder</dt><dd title="' + esc(dir) + '">' + esc(dir) + "</dd></dl>" +
        '<label class="check danger"><input type="checkbox" id="wipe" /> Also delete my people, notes and files</label>' +
        '<div class="foot"><button class="btn" id="cancel" autofocus>Cancel</button>' +
        '<button class="btn danger" id="go">Remove</button></div>'
    );
    on("cancel", quit);
    on("go", function () {
      var wipe = document.getElementById("wipe").checked;
      progressScreen("Removing");
      setBusy(true);
      invoke("run_uninstall", { deleteData: wipe })
        .then(function () {
          setBusy(false);
          var bar = document.getElementById("bar");
          if (bar) bar.style.width = "100%";
          show(
            CHECK + "<h1>Kesteral is removed</h1>" +
              (wipe ? "" : '<dl class="facts"><dt>Your data</dt><dd title="' + esc(info.dataDir) + '">' +
                esc(info.dataDir) + "</dd></dl>") +
              '<div class="foot"><button class="btn primary" id="close2" autofocus>Close</button></div>'
          );
          on("close2", quit);
        })
        .catch(function (e) {
          setBusy(false);
          uninstallScreen(String(e));
        });
    });
  }

  function missingScreen() {
    show(
      "<h1>Nothing to remove</h1>" +
        '<div class="error">Kesteral isn\'t installed for this user.</div>' +
        '<div class="foot"><button class="btn primary" id="close2" autofocus>Close</button></div>'
    );
    on("close2", quit);
  }

  // ---------- Start ----------

  closeBtn.addEventListener("click", quit);
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape") quit();
  });
  document.addEventListener("contextmenu", function (e) {
    e.preventDefault();
  });

  invoke("info").then(function (i) {
    info = i;
    dir = i.dir;
    document.getElementById("version").textContent = i.version;
    if (i.mode === "uninstall") uninstallScreen();
    else if (i.mode === "missing") missingScreen();
    else if (i.checkUpdates) checkForUpdate();
    else installScreen();
  });

  // ---------- Newer version on GitHub ----------

  // Always install the newest release: if GitHub has a newer setup, fetch it
  // and hand over to it. Offline or no newer release: carry on with this one.
  function checkForUpdate() {
    show('<h1>Checking for a newer version…</h1><div class="status" aria-live="polite">One moment</div>');
    invoke("check_update")
      .then(function (newer) {
        if (!newer) return installScreen();
        progressScreen("Getting version " + newer);
        setBusy(true);
        return invoke("apply_update").catch(function () {
          setBusy(false);
          installScreen("Couldn't download version " + newer + ". You can install this version instead.");
        });
      })
      .catch(function () {
        installScreen();
      });
  }
})();
