// The report page. It fills in a form on GitHub and never sends anything by itself.
import { $, $$, el, word } from "./kit.js";

const REPO = "https://github.com/SepTheDevy/Redemption-gate";
const LONGEST = 6000;

const filled = (form) => $$("input, textarea", form).filter((field) => !("skip" in field.dataset) && field.value.trim());
const asText = (form) => filled(form).map((field) => (field.name === "title" ? field.value.trim() : `${field.dataset.label}\n${field.value.trim()}`)).join("\n\n");

async function copy(text) {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

export default function report(app) {
  const page = $("#report"), data = window.ROADMAP;
  let title = "Report a bug";

  for (const form of $$("form", page)) {
    const status = $(".status", form);
    const say = (...parts) => { status.replaceChildren(...parts); status.scrollIntoView({ block: "nearest" }); };
    const byHand = (text) => {
      const area = el("textarea", { readonly: true, "data-skip": true, rows: "3", "aria-label": "Your text" });
      area.value = text;
      say("Press Ctrl+C to copy the text below.", area);
      area.select();
    };
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const url = new URL(form.action), text = asText(form);
      url.searchParams.set("template", form.dataset.template);
      for (const field of filled(form)) url.searchParams.set(field.name, field.value.trim());
      const long = url.href.length > LONGEST;
      let copied = null;
      if (long) {
        copied = copy(text);
        for (const field of filled(form)) if (field.name !== "title") url.searchParams.delete(field.name);
      }
      const link = () => el("a.link", { href: url.href, target: "_blank", rel: "noopener" }, "open it here");
      link().click();
      say(long ? "That is a long report, so it was copied instead. Paste it into the page that opened." : "GitHub opens in a new tab with your words filled in. Check them there and press Create.", " If nothing opened, ", link(), ".");
      copied?.then((done) => done || byHand(text));
    });
    $("[data-copy]", form).addEventListener("click", async () => {
      const text = asText(form);
      if (!filled(form).some((field) => field.name !== "version")) return say("Fill in the form first.");
      if (await copy(text)) say("Copied. Paste it wherever you like.");
      else byHand(text);
    });
  }
  const version = $("[name=version]", page);
  if (data?.version && !version.value) version.value = data.version;

  $("#known ul").replaceChildren(...data.streams.flatMap((stream) => stream.known).map((text) => el("li", null, text)));

  // Read the open reports only when somebody wants to see them.
  const box = $("#reports .reports");
  let asked = false;
  $("#reports").addEventListener("toggle", async (event) => {
    if (!event.target.open || asked) return;
    asked = true;
    box.replaceChildren(el("p.note", null, "Asking GitHub…"));
    const more = () => el("p", null, el("a.link", { href: `${REPO}/issues`, target: "_blank", rel: "noopener" }, "All reports on GitHub"));
    try {
      const answer = await fetch("https://api.github.com/repos/SepTheDevy/Redemption-gate/issues?state=open&per_page=50", { headers: { Accept: "application/vnd.github+json" } });
      if (!answer.ok) throw new Error(answer.status);
      const list = (await answer.json()).filter((item) => !item.pull_request && String(item.html_url).startsWith(`${REPO}/issues/`)).slice(0, 8);
      const day = (when) => new Date(when).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });
      box.replaceChildren(list.length ? el("ul", null, list.map((item) => el("li", null, el("a.link", { href: item.html_url, target: "_blank", rel: "noopener" }, String(item.title)), el("small", null, day(item.created_at))))) : el("p", null, "Nothing is open right now."), more());
    } catch {
      asked = false;
      box.replaceChildren(el("p", null, "The list could not be loaded."), more());
    }
  });

  return {
    title: () => title,
    enter(sub) {
      title = sub === "idea" ? "Got an idea?" : "Report a bug";
      $("#report-title").replaceChildren(word(title));
      app.tab(page, sub === "idea" ? "idea" : "bug", "bug");
      app.clips.show("london-a");
    },
    share: () => 0.2,
    window: () => 0,
  };
}
