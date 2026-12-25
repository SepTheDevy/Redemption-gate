// Top bar, the changing scenery and the picture viewer. The page reads fine without any of it.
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

const slides = [...document.querySelectorAll(".slide")];
const place = document.getElementById("place");
if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
  let now = 0;
  // A scene is fetched only when its turn is near.
  const load = (slide) => {
    if (slide.dataset.src) {
      slide.style.backgroundImage = `url(${slide.dataset.src})`;
      delete slide.dataset.src;
    }
  };
  load(slides[1]);
  setInterval(() => {
    if (document.hidden) return;
    slides[now].classList.remove("on");
    now = (now + 1) % slides.length;
    load(slides[now]);
    load(slides[(now + 1) % slides.length]);
    slides[now].classList.add("on");
    place.textContent = slides[now].dataset.place;
  }, 7000);
}

const viewer = document.getElementById("viewer");
const pictures = [...document.querySelectorAll("a.zoom")];
const large = viewer.querySelector("img");
const caption = viewer.querySelector("figcaption");
let shown = 0;

const show = (index) => {
  shown = (index + pictures.length) % pictures.length;
  const link = pictures[shown];
  large.src = link.href;
  large.alt = link.querySelector("img").alt;
  caption.textContent = link.dataset.caption;
};

if (typeof viewer.showModal === "function") {
  pictures.forEach((link, index) => {
    link.addEventListener("click", (event) => {
      if (event.ctrlKey || event.metaKey || event.shiftKey) return;
      event.preventDefault();
      show(index);
      viewer.showModal();
    });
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
