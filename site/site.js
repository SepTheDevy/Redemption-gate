// The top bar, the moving scenery and the picture viewer. The pages read fine without any of it.
const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

const bar = document.getElementById("bar");
const menu = document.getElementById("menu");
const shade = () => bar.classList.toggle("solid", window.scrollY > 40);
window.addEventListener("scroll", shade, { passive: true });
shade();
menu.addEventListener("click", () => {
  menu.setAttribute("aria-expanded", String(bar.classList.toggle("open")));
});
document.getElementById("links").addEventListener("click", (event) => {
  if (event.target.closest("a")) {
    bar.classList.remove("open");
    menu.setAttribute("aria-expanded", "false");
  }
});

// The changing scenery at the top of the front page.
const slides = [...document.querySelectorAll(".slide")];
if (slides.length > 1) {
  const place = document.getElementById("place");
  const dots = document.getElementById("dots");
  let now = 0;
  let timer = 0;
  // A scene is fetched only when its turn is near.
  const load = (slide) => {
    if (slide.dataset.src) {
      slide.style.backgroundImage = `url(${slide.dataset.src})`;
      delete slide.dataset.src;
    }
  };
  const show = (next) => {
    if (next === now) return;
    const old = slides[now];
    now = next;
    load(slides[now]);
    load(slides[(now + 1) % slides.length]);
    old.classList.remove("on");
    old.classList.add("leaving");
    setTimeout(() => old.classList.remove("leaving"), 1900);
    slides[now].classList.remove("leaving");
    slides[now].classList.add("on");
    place.textContent = slides[now].dataset.place;
    [...dots.children].forEach((dot, index) => dot.setAttribute("aria-current", String(index === now)));
  };
  const run = () => {
    clearInterval(timer);
    if (!still) timer = setInterval(() => document.hidden || show((now + 1) % slides.length), 7000);
  };
  slides.forEach((slide, index) => {
    const dot = document.createElement("button");
    dot.type = "button";
    dot.setAttribute("aria-label", `Show ${slide.dataset.place}`);
    dot.setAttribute("aria-current", String(index === 0));
    dot.addEventListener("click", () => {
      show(index);
      run();
    });
    dots.append(dot);
  });
  load(slides[1]);
  run();
}

// Embers drifting up.
document.querySelectorAll("canvas.embers").forEach((canvas) => {
  if (still) return;
  const ink = canvas.getContext("2d");
  let width = 0;
  let height = 0;
  let sparks = [];
  let frame = 0;
  let seen = false;
  const spark = (anywhere) => ({
    x: Math.random() * width,
    y: anywhere ? Math.random() * height : height + 10,
    size: 0.6 + Math.random() * 1.9,
    rise: 0.15 + Math.random() * 0.6,
    sway: Math.random() * Math.PI * 2,
    glow: 0.25 + Math.random() * 0.7,
  });
  const fit = () => {
    const box = canvas.getBoundingClientRect();
    const scale = Math.min(window.devicePixelRatio || 1, 1.5);
    width = box.width;
    height = box.height;
    canvas.width = width * scale;
    canvas.height = height * scale;
    ink.setTransform(scale, 0, 0, scale, 0, 0);
    const wanted = Math.round(Math.min(90, (width * height) / 14000));
    sparks = Array.from({ length: wanted }, () => spark(true));
  };
  const draw = (time) => {
    frame = 0;
    if (!seen || document.hidden) return;
    ink.clearRect(0, 0, width, height);
    ink.globalCompositeOperation = "lighter";
    sparks.forEach((one, index) => {
      one.y -= one.rise;
      one.x += Math.sin(time / 1400 + one.sway) * 0.3;
      if (one.y < -10) sparks[index] = spark(false);
      const flicker = one.glow * (0.6 + 0.4 * Math.sin(time / 260 + one.sway * 3));
      ink.fillStyle = `rgba(255, 150, 70, ${flicker * 0.16})`;
      ink.beginPath();
      ink.arc(one.x, one.y, one.size * 3.4, 0, Math.PI * 2);
      ink.fill();
      ink.fillStyle = `rgba(255, 214, 150, ${flicker})`;
      ink.beginPath();
      ink.arc(one.x, one.y, one.size * 0.8, 0, Math.PI * 2);
      ink.fill();
    });
    frame = requestAnimationFrame(draw);
  };
  const wake = () => {
    if (!frame && seen && !document.hidden) frame = requestAnimationFrame(draw);
  };
  fit();
  window.addEventListener("resize", fit);
  document.addEventListener("visibilitychange", wake);
  new IntersectionObserver(([entry]) => {
    seen = entry.isIntersecting;
    wake();
  }).observe(canvas);
});

// Pieces rise into place as you reach them.
if (!still && "IntersectionObserver" in window) {
  const watcher = new IntersectionObserver(
    (entries) => {
      entries.forEach((entry) => {
        if (!entry.isIntersecting) return;
        entry.target.classList.add("in");
        watcher.unobserve(entry.target);
        // Once it has arrived, the piece goes back to its own hover movement.
        setTimeout(() => entry.target.classList.remove("reveal", "in"), 1900);
      });
    },
    { rootMargin: "0px 0px -7% 0px" },
  );
  const pieces = document.querySelectorAll(
    "main h2, main .big, .three article, .grid article, .columns .card, .two .card, .steps li, .framed, .keys p, .chapter .text, .throne-grid, .throne-strip a, .shots a, .night > li, .table-scroll, .pair figure, .total, .stream, .log > li, details.ask, .issues li",
  );
  pieces.forEach((piece) => {
    const kin = piece.parentElement.children;
    piece.style.setProperty("--delay", `${(Array.prototype.indexOf.call(kin, piece) % 4) * 0.09}s`);
    piece.classList.add("reveal");
    watcher.observe(piece);
  });
}

// Backdrops drift a little slower than the page.
const drifting = [...document.querySelectorAll("[data-drift]")];
if (!still && drifting.length) {
  let queued = false;
  const drift = () => {
    queued = false;
    drifting.forEach((layer) => {
      const box = layer.parentElement.getBoundingClientRect();
      if (box.bottom < 0 || box.top > window.innerHeight) return;
      const offset = (box.top + box.height / 2 - window.innerHeight / 2) * -Number(layer.dataset.drift);
      const limit = box.height * 0.1;
      layer.style.transform = `translate3d(0, ${Math.max(-limit, Math.min(limit, offset))}px, 0)`;
    });
  };
  const queue = () => {
    if (!queued) {
      queued = true;
      requestAnimationFrame(drift);
    }
  };
  window.addEventListener("scroll", queue, { passive: true });
  window.addEventListener("resize", queue);
  drift();
}

// Gallery filters.
document.querySelectorAll(".filters").forEach((filters) => {
  const shots = [...document.querySelectorAll(".shots a")];
  filters.addEventListener("click", (event) => {
    const chosen = event.target.closest("button");
    if (!chosen) return;
    [...filters.children].forEach((button) => button.setAttribute("aria-pressed", String(button === chosen)));
    let place = 0;
    shots.forEach((shot) => {
      const keep = chosen.dataset.filter === "all" || shot.dataset.city === chosen.dataset.filter;
      shot.hidden = !keep;
      shot.classList.remove("pop", "reveal");
      if (keep) {
        void shot.offsetWidth;
        shot.style.animationDelay = `${(place++ % 9) * 0.05}s`;
        shot.classList.add("pop");
      }
    });
  });
});

// The large picture viewer.
if (document.querySelector("a.zoom") && typeof HTMLDialogElement === "function") {
  const viewer = document.createElement("dialog");
  viewer.className = "viewer";
  viewer.setAttribute("aria-label", "Picture viewer");
  viewer.innerHTML = `
    <button type="button" class="close" aria-label="Close">×</button>
    <button type="button" class="prev" aria-label="Previous picture">‹</button>
    <figure><img alt=""><figcaption></figcaption></figure>
    <button type="button" class="next" aria-label="Next picture">›</button>`;
  document.body.append(viewer);
  const large = viewer.querySelector("img");
  const caption = viewer.querySelector("figcaption");
  let set = [];
  let shown = 0;
  const show = (index) => {
    shown = (index + set.length) % set.length;
    const link = set[shown];
    large.src = link.href;
    large.alt = link.querySelector("img").alt;
    caption.textContent = link.dataset.caption || "";
  };
  document.addEventListener("click", (event) => {
    const link = event.target.closest("a.zoom");
    if (!link || event.ctrlKey || event.metaKey || event.shiftKey) return;
    event.preventDefault();
    set = [...document.querySelectorAll("a.zoom:not([hidden])")];
    show(set.indexOf(link));
    viewer.showModal();
  });
  viewer.querySelector(".close").addEventListener("click", () => viewer.close());
  viewer.querySelector(".prev").addEventListener("click", () => show(shown - 1));
  viewer.querySelector(".next").addEventListener("click", () => show(shown + 1));
  viewer.addEventListener("click", (event) => {
    if (event.target === viewer) viewer.close();
  });
  viewer.addEventListener("keydown", (event) => {
    if (event.key === "ArrowLeft") show(shown - 1);
    if (event.key === "ArrowRight") show(shown + 1);
  });
}
