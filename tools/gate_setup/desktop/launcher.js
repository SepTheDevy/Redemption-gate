// The site already owns the scene, ankh, petals, guide, practice fight and navigation.
// Replace the two download surfaces before it measures them. No remote HTML or scripts.
import controls from "./controls.js";

const $ = (selector) => document.querySelector(selector);
const all = (selector) => document.querySelectorAll(selector);
const fragment = (name) => $(name).content.cloneNode(true);
const version = $('meta[name="gate-version"]').content;
const bridge = window.chrome.webview;
const send = (command) => bridge.postMessage(command);

try { sessionStorage.setItem("opened", "1"); } catch { /* The intro is skippable. */ }
$(".top").prepend(fragment("#home-tools"));
$(".cover-words").replaceChildren(fragment("#game-actions"));
$("#download").replaceChildren(fragment("#release-desk"));
for (const figure of fragment("#current-shots").querySelectorAll("figure")) {
  $('.shots figure[data-shot="' + figure.dataset.shot + '"]').replaceWith(figure);
}
for (const p of all("#how p")) {
  if (p.textContent.includes("in the Armoury")) {
    p.textContent = "Visit merchants, take on quests and train in havens. Read scrolls to learn Disciplines. Press T on gear to inspect its sockets and fit gems.";
  }
}
for (const link of all('a[href$="/docs/CONTROLS.md"]')) {
  const search = document.createElement("button");
  search.className = "button slim";
  search.type = "button";
  search.dataset.controls = "";
  search.textContent = "Search all controls";
  link.replaceWith(search);
}
$(".medal img").src = "art/h/updates.svg";
$(".medal img").alt = "Updates";
$(".medal").setAttribute("aria-label", "Updates and changelog");
$(".medal").dataset.tip = "Updates and changelog";
const website = $(".side a[target]");
website.href = "https://septhedevy.github.io/Redemption-gate/";
website.querySelector("span").textContent = "Website";
for (const label of all("[data-edition]")) label.textContent = "v" + version;
const latest = $("#download .issue");
if (window.ROADMAP) {
  const road = window.ROADMAP;
  road.version = version;
  road.updated = latest.querySelector(".dateline span:last-child").textContent;
  const screen = road.streams.find((s) => s.id === "screen");
  if (screen) {
    screen.status = "testing";
    screen.label = "In testing";
    screen.why = "The bag, character, trade, map, journal, conversations, saves and settings now share the new interface.";
    screen.phases = [
      ["Main screen and hotbar", "done"], ["Bag and equipment", "done"],
      ["Party, storage and trade", "done"], ["Powers, sheet, journal, map and talks", "done"],
      ["Menus, settings, saves and help", "done"], ["Campaign playtesting", "part"],
    ];
    screen.done.push(screen.why);
    screen.left = ["Test the new interface throughout the campaign and with existing saves.", "Check controls and readability on different screens."];
  }
  const installer = road.streams.find((s) => s.id === "release");
  if (installer) {
    installer.status = "testing";
    installer.phases.push(["Desktop launcher and one-click updates", "done"]);
    installer.done = [
      "The launcher includes the world tour, turn practice, roadmap, searchable controls and changelog.",
      "The update button checks the Windows ZIP against the SHA-256 digest from GitHub.",
      "Setup and repair use your original game and preserve your saved games.",
    ];
    installer.known = installer.known.filter((line) => !line.includes("outdated developer test"));
    installer.known.push("The launcher uses the basic window if the WebView2 Runtime is unavailable.");
  }
  road.now.unshift("Playtesting the updated game windows and launcher.");
  road.next = road.next.filter((item) => !item.startsWith("The rest of the new screen"));
  const archived = [...all("#archive .issue")].map((item) => item.dataset.releaseNumber);
  for (const [date, title, lines] of road.updates) {
    if (archived.some((number) => title.startsWith("Version " + number + " "))) continue;
    const article = document.createElement("article");
    const day = document.createElement("small");
    const heading = document.createElement("h3");
    day.textContent = date;
    heading.textContent = title;
    article.append(day, heading);
    for (const line of lines) {
      const row = document.createElement("p");
      row.textContent = line;
      article.append(row);
    }
    $("#archive").append(article);
  }
}

const manual = $("#controls"), query = $("#key-search"), preset = $("#key-set");
function renderKeys() {
  const needle = query.value.toLowerCase().trim().split(/\s+/);
  const results = document.createDocumentFragment();
  for (const [group, action, primary, alternate] of controls) {
    if ((alternate === null) !== (preset.value === "mouse")) continue;
    const binding = preset.value === "mines" ? alternate : primary;
    const text = [group, action, binding].join(" ").toLowerCase();
    if (!needle.every((part) => text.includes(part))) continue;
    const row = document.createElement("div");
    const key = document.createElement("dt"), description = document.createElement("dd");
    const category = document.createElement("small");
    category.textContent = group;
    key.append(category, action);
    description.textContent = binding;
    row.append(key, description);
    results.append(row);
  }
  $("#no-match").hidden = results.childElementCount > 0;
  $("#key-results").replaceChildren(results);
  $("#controls .window-body").scrollTop = 0;
}
query.addEventListener("input", renderKeys);
preset.addEventListener("change", renderKeys);
function showControls() {
  renderKeys();
  manual.showModal();
  query.select();
}
document.addEventListener("keydown", (event) => {
  if (event.key === "F12" && !$("dialog[open]") && !event.repeat) {
    event.preventDefault();
    showControls();
  }
});
manual.addEventListener("click", (event) => {
  if (event.target === manual || event.target.closest("[data-dismiss]")) manual.close();
});

const setup = $("#game-setup"), job = $("#operation");
let settings, notified = false, noticeTimer;
function notify(text) {
  const box = $("#notice");
  clearTimeout(noticeTimer);
  box.textContent = text;
  box.hidden = false;
  noticeTimer = setTimeout(() => { box.hidden = true; }, 7000);
}

function showSetup() {
  if (!setup.open && !job.open) setup.showModal();
}

function sync(data) {
  settings = data;
  for (const item of all("[data-install-only]")) item.hidden = data.local;
  $("#local-info").hidden = !data.local;
  $("#local-textures").textContent = data.hd ? "HD textures are installed." : "Using original textures.";
  $("#game-folder").textContent = data.folder || "Choose the folder containing Vampire.exe";
  $("#folder-state").textContent = data.found ? "Game found. Setup uses a separate copy and keeps your saves." :
    "Pick Vampire.exe or drag your Steam or GOG game folder here.";
  $("#texture-note").textContent = data.mode === "original" ? "Use the original textures. Any installed HD pack stays available." :
    data.mode === "auto" ? "Looks for Neural Redemption v1 in the game folder or Downloads, then falls back to original textures." : data.pack;
  for (const button of all("#packs button")) button.setAttribute("aria-pressed", String(data.mode === button.dataset.command));
  $("#shortcuts").checked = data.shortcuts;
  $("#shortcut-row").hidden = !data.canShortcut;
  $('[data-command="repair"]').disabled = !data.found;
  $('[data-command="log"]').textContent = data.local ? "Game log" : "Setup log";
  for (const button of all("[data-launch]")) {
    const label = data.installed && data.found ? "Play" : !data.found ? "Find game" :
      button.closest("dialog") ? "Set up & play" : "Set up game";
    button.disabled = false;
    button.querySelector("b").textContent = label;
    button.classList.toggle("long", label.length > 5);
  }
  if (data.updated && !notified) {
    notify("Updated to version " + version + ".");
    notified = true;
  }
}

function release(data) {
  const available = data.state === "new", checking = data.state === "checking";
  document.documentElement.dataset.release = data.state;
  const full = available ? "Update to " + data.version : checking ? "Checking…" : "Check for updates";
  const small = available ? full : checking ? "Checking GitHub…" : data.state === "offline" ? "Retry check" : "Up to date";
  for (const button of all("[data-update]")) {
    button.disabled = checking;
    button.dataset.command = available ? "install" : "check";
    button.querySelector("span").textContent = button.closest(".edition") ? small : full;
    button.querySelector("use").setAttribute("href", available ? "#i-down" : "#i-refresh");
    button.dataset.tip = available ? "Download, verify and restart" : data.info;
    button.dataset.tipMore = available ? Math.ceil(data.bytes / 1048576) + " MB from GitHub" : "Check for updates";
    button.setAttribute("aria-label", full);
  }
  $("#release-note").textContent = data.info;
  $("#incoming").hidden = !available;
  if (available) {
    $("#incoming h3").textContent = "What's new in " + data.version;
    // GitHub release text is untrusted. Do not interpret links, Markdown or HTML here.
    $("#incoming div").textContent = data.notes || "A new Windows build is available on GitHub.";
    $(".dispatch small").textContent = "Update available";
    $(".dispatch b").textContent = "Read the " + data.version + " changelog";
  } else {
    $(".dispatch small").textContent = "What's new in v" + latest.dataset.releaseNumber;
    $(".dispatch b").textContent = latest.querySelector("h3").textContent;
  }
}

function progress(data) {
  const update = Number.isInteger(data.percent);
  $("#doing").textContent = update ? "Updating Redemption Gate" : "Redemption Gate";
  $("#job-detail").textContent = data.text + (data.percent >= 0 ? " · " + data.percent + "%" : "");
  if (data.percent >= 0) $("progress").value = data.percent;
  else $("progress").removeAttribute("value");
  $('[data-command="cancel"]').hidden = !data.cancel;
  if (!job.open) job.showModal();
}
job.addEventListener("cancel", (event) => event.preventDefault());
setup.addEventListener("click", (event) => {
  if (event.target === setup || event.target.closest("[data-dismiss]")) setup.close();
});
$("#shortcuts").addEventListener("change", () => send("shortcuts"));
document.addEventListener("click", (event) => {
  const button = event.target.closest("button");
  if (!button || button.disabled) return;
  if (button.hasAttribute("data-setup")) return showSetup();
  if (button.hasAttribute("data-controls")) return showControls();
  if (button.hasAttribute("data-launch")) {
    if (!settings) return;
    if (!settings.found) return setup.open ? send("browse") : showSetup();
    if (!settings.installed && !setup.open) return showSetup();
    return send("play");
  }
  if (button.dataset.command) send(button.dataset.command);
});
document.addEventListener("dragover", (event) => {
  event.preventDefault();
  event.dataTransfer.dropEffect = !settings?.local && !job.open ? "copy" : "none";
});
document.addEventListener("drop", (event) => {
  event.preventDefault();
  if (settings?.local || job.open) return;
  if (bridge.postMessageWithAdditionalObjects) {
    bridge.postMessageWithAdditionalObjects("drop", Array.from(event.dataTransfer.files));
  } else showSetup();
});
bridge.addEventListener("message", ({ data }) => {
  switch (data.type) {
    case "settings": sync(data); break;
    case "setup": showSetup(); break;
    case "release": release(data); break;
    case "busy": progress(data); break;
    case "idle":
      job.close();
      if (data.message) notify(data.message);
      break;
  }
});
window.addEventListener("DOMContentLoaded", () => {
  if (window.pageStarted && document.documentElement.classList.contains("live")) send("ready");
});
