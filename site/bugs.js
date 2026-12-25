// The Report a bug page: turns a form into a filled-in GitHub report, or into text to copy,
// and lists the reports that are still open. Nothing is sent anywhere until you send it on GitHub.
(() => {
  const repo = "https://github.com/SepTheDevy/Redemption-gate";
  // GitHub refuses very long addresses, so a long report travels by clipboard instead.
  const longest = 6000;

  const make = (tag, attributes = {}, ...children) => {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) node.setAttribute(name, value);
    node.append(...children);
    return node;
  };

  const version = document.querySelector("input[name=version]");
  if (version && window.ROADMAP?.version) version.value = window.ROADMAP.version;

  const filled = (form) =>
    [...form.elements]
      .filter((field) => field.name && field.value.trim())
      .map((field) => [field.name, field.value.trim(), field.dataset.label]);

  const asText = (form) =>
    filled(form)
      .map(([name, value, label]) => (name === "title" ? value : `${label}:\n${value}`))
      .join("\n\n");

  const copy = async (text, said) => {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // No clipboard access: put the text on the page, selected, ready for Ctrl+C.
      const box = make("textarea", { readonly: "", rows: "8", "aria-label": "The report as text" });
      box.value = text;
      said.after(box);
      box.select();
      return false;
    }
  };

  const say = (said, ...words) => {
    said.closest("form").querySelector("textarea[readonly]")?.remove();
    said.replaceChildren(...words);
  };

  for (const form of document.querySelectorAll("form.report")) {
    const said = form.querySelector(".said");

    form.querySelector("[data-copy]").addEventListener("click", async () => {
      if (!filled(form).length) return say(said, "Fill in the form first.");
      say(said);
      const copied = await copy(asText(form), said);
      said.textContent = copied ? "Copied. Paste it wherever you like." : "Press Ctrl+C to copy the text below.";
    });

    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      const address = new URL(form.action);
      address.searchParams.set("template", form.dataset.template);
      for (const [name, value] of filled(form)) address.searchParams.set(name, value);

      let words = "GitHub opens in a new tab with your words filled in. Check them there and press Create.";
      let target = address.href;
      const tooLong = target.length > longest;
      if (tooLong) {
        const short = new URL(form.action);
        short.searchParams.set("template", form.dataset.template);
        short.searchParams.set("title", form.elements.title.value.trim());
        target = short.href;
      }

      // Copying has to start while this page still has the keyboard, so before the new tab opens.
      say(said);
      const copying = tooLong ? copy(asText(form), said) : null;
      const link = make("a", { href: target, target: "_blank", rel: "noopener" }, "open it here");
      link.click();
      if (copying) {
        const copied = await copying;
        words = copied
          ? "That is a long report, so it was copied instead. Paste it into the page that opened."
          : "That is a long report. Copy the text below and paste it into the page that opened.";
      }
      said.replaceChildren(words, " If nothing opened, ", link, ".");
    });
  }

  // Open reports, newest first. The titles are other people's words, so they are only ever text.
  const list = document.getElementById("issues");
  if (!list) return;
  const note = (words) => make("li", {}, make("a", { href: `${repo}/issues` }, words));

  fetch("https://api.github.com/repos/SepTheDevy/Redemption-gate/issues?state=open&per_page=50", {
    headers: { Accept: "application/vnd.github+json" },
  })
    .then((answer) => (answer.ok ? answer.json() : Promise.reject(answer.status)))
    .then((all) => {
      const reports = all.filter((item) => !item.pull_request && item.html_url.startsWith(`${repo}/issues/`));
      if (!reports.length) return list.replaceChildren(note("Nothing is open right now."));
      list.replaceChildren(
        ...reports.map((item) => {
          const day = new Date(item.created_at).toLocaleDateString("en-GB", {
            day: "numeric",
            month: "long",
            year: "numeric",
          });
          return make(
            "li",
            {},
            make("a", { href: item.html_url }, item.title),
            make("small", {}, `#${item.number} · ${day}`),
          );
        }),
      );
    })
    .catch(() => list.replaceChildren(note("The list could not be loaded. See the reports on GitHub.")));
})();
