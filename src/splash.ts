// The opening splash (index.html, splash.css) goes once the app is ready: the emblem grows past
// you, blurring as it fades, and as it's nearly gone the app fades in. Picked in the splash lab
// (DECISIONS.md, 2026-12-08).

/** The least time it's up, so you see it whole: its 260 ms entrance (splash.css), then a moment. */
const HOLD_MS = 700;
const EXIT_MS = 400;
/** The emblem's scale and blur as it's gone. */
const ZOOM = 1.8;
const BLUR = 6;
/** The app fading in, starting this long before the emblem has gone. */
const APP_MS = 180;
const OVERLAP_MS = 120;
/** Quick to start, so it answers at once, then easing off. */
const EXIT = "cubic-bezier(0.33, 1, 0.68, 1)";

let going = false;

/** Takes the splash away. Nothing once it's gone, or on a page without one (the labs). */
export async function hideSplash() {
  const splash = document.getElementById("splash");
  if (!splash || going) return;
  going = true;
  const stage = splash.querySelector<HTMLElement>(".stage");
  // Timed from when it started moving, not from the page's start: the first frames can come late.
  const started = stage?.getAnimations()[0]?.startTime;
  const wait = (typeof started === "number" ? started : 0) + HOLD_MS - performance.now();
  if (wait > 0) await new Promise((r) => setTimeout(r, wait));
  const html = document.documentElement;
  // It gave way by itself already (splash.css, after 8 s): the app is showing.
  if (getComputedStyle(splash).visibility === "hidden") {
    html.classList.remove("splash");
    splash.remove();
    return;
  }
  const reduced = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const mark = splash.querySelector<HTMLElement>(".mark");
  // The breathing stops where it is, and the zoom starts from there.
  if (stage) {
    try {
      stage.getAnimations().forEach((a) => a.commitStyles());
    } catch {
      // Not drawn: nothing to hold.
    }
    stage.style.animation = "none";
  }
  const exitMs = reduced ? 150 : EXIT_MS;
  const appAt = Math.max(0, exitMs - OVERLAP_MS);
  const app = [...document.body.children].filter((el): el is HTMLElement => el !== splash && el instanceof HTMLElement && el.tagName !== "SCRIPT");
  const done = [
    mark?.animate(
      reduced
        ? [{ opacity: 1 }, { opacity: 0 }]
        : [
            { transform: "scale(1)", filter: "blur(0px)", opacity: 1 },
            { transform: `scale(${ZOOM})`, filter: `blur(${BLUR}px)`, opacity: 0 },
          ],
      { duration: exitMs, easing: EXIT, fill: "forwards" },
    ),
    // Hidden until its turn by the fill, not by splash.css any more.
    ...app.map((el) => el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: APP_MS, delay: appAt, easing: "ease-out", fill: "backwards" })),
  ];
  html.classList.remove("splash");
  // The app takes clicks the moment it starts to show.
  setTimeout(() => (splash.style.pointerEvents = "none"), appAt);
  await Promise.all(done.map((a) => a?.finished)).catch(() => {});
  splash.remove();
}
