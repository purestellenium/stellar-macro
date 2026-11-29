/**
 * Page slides, like the pages on stelle.codes, and the "Reduced animations"
 * setting. The setting is kept in localStorage; app.html applies it before
 * the first paint as <html data-motion="reduced">, which layout.css uses to
 * cut every CSS animation and transition short.
 */

/** stelle.codes' easing: cubic-bezier(0.2, 0.8, 0.2, 1). */
export function ease(t: number) {
  const bez = (a: number, b: number, u: number) => 3 * a * u * (1 - u) ** 2 + 3 * b * u * u * (1 - u) + u ** 3;
  let lo = 0,
    hi = 1,
    u = t;
  for (let i = 0; i < 20; i++) {
    u = (lo + hi) / 2;
    if (bez(0.2, 0.2, u) < t) lo = u;
    else hi = u;
  }
  return bez(0.8, 1, u);
}

export const reduced = () => document.documentElement.dataset.motion === "reduced";

export function setReduced(on: boolean) {
  document.documentElement.dataset.motion = on ? "reduced" : "full";
  try {
    localStorage.setItem("motion", on ? "reduced" : "full");
  } catch {}
}

/** A whole page slides in from the side it's going to (`from` = 1: from the right). */
export function pan(_: Element, { from }: { from: number }) {
  return {
    duration: reduced() ? 0 : 500,
    easing: ease,
    css: (t: number, u: number) => `transform: translateX(${from * u * 100}%); opacity: ${t}`,
  };
}

/** Switching between setup and the main screen: fade while drifting `y` px (setup sits above). */
export function drift(_: Element, { y, delay = 0 }: { y: number; delay?: number }) {
  return {
    duration: reduced() ? 0 : 450,
    delay: reduced() ? 0 : delay,
    easing: ease,
    css: (t: number, u: number) => `transform: translateY(${u * y}px); opacity: ${t}`,
  };
}
