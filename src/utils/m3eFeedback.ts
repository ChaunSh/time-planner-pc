/**
 * Material 3 Expressive tactile feedback controller.
 *
 * Replaces Android WebView's rectangular tap-highlight mask with pill-preserving
 * circular ripple state layers and spring-driven press feedback across platforms,
 * while respecting prefers-reduced-motion and keeping native titlebar controls
 * untouched.
 */

const INTERACTIVE_SELECTOR = [
  ".btn",
  ".icon-button",
  ".nav-item",
  ".mobile-nav__item",
  ".segmented__item",
  ".view-switch__item",
  ".settings-tabs__item",
  ".ai-pill-tabs__item",
  ".ai-filter-chip",
  ".todo-summary-card",
  ".accent-swatch",
  ".lan-discovery-row",
  ".m3-select-trigger",
  ".m3-picker-trigger",
  ".m3-select-option",
  ".m3-cal-day",
  ".deadline-inline-chip",
  ".reminder-chip",
  ".agenda-check",
].join(", ");

const MIN_PRESS_DWELL_MS = 110;
const RIPPLE_FADE_MS = 280;

let installed = false;

function prefersReducedMotion(): boolean {
  return (
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-reduced-motion: reduce)").matches
  );
}

function isDisabled(element: HTMLElement): boolean {
  if ("disabled" in element && Boolean((element as HTMLButtonElement).disabled)) {
    return true;
  }
  return element.getAttribute("aria-disabled") === "true";
}

function ensureRippleLayer(target: HTMLElement): HTMLSpanElement {
  let layer = target.querySelector<HTMLSpanElement>(":scope > .m3e-ripple-layer");
  if (!layer) {
    layer = document.createElement("span");
    layer.className = "m3e-ripple-layer";
    layer.setAttribute("aria-hidden", "true");
    target.appendChild(layer);
  }
  const radius = window.getComputedStyle(target).borderRadius;
  if (radius && radius !== "0px") {
    layer.style.clipPath = `inset(0 round ${radius})`;
  } else {
    layer.style.removeProperty("clip-path");
  }
  return layer;
}

export function installM3eFeedback(): void {
  if (installed || typeof document === "undefined") return;
  installed = true;

  document.addEventListener(
    "pointerdown",
    (event: PointerEvent) => {
      if (event.button !== 0 && event.pointerType === "mouse") return;
      const rawTarget = event.target;
      if (!(rawTarget instanceof Element)) return;
      if (rawTarget.closest(".window-control")) return;

      const target = rawTarget.closest<HTMLElement>(INTERACTIVE_SELECTOR);
      if (!target || isDisabled(target)) return;

      const pressedAt = performance.now();
      target.classList.add("m3e-pressed");

      let ripple: HTMLSpanElement | null = null;
      if (!prefersReducedMotion()) {
        const rect = target.getBoundingClientRect();
        if (rect.width > 0 && rect.height > 0) {
          const layer = ensureRippleLayer(target);
          const localX = event.clientX - rect.left;
          const localY = event.clientY - rect.top;
          const dx = Math.max(localX, rect.width - localX);
          const dy = Math.max(localY, rect.height - localY);
          const diameter = Math.ceil(Math.hypot(dx, dy) * 2.15);

          ripple = document.createElement("span");
          ripple.className = "m3e-ripple";
          ripple.setAttribute("aria-hidden", "true");
          ripple.style.width = `${diameter}px`;
          ripple.style.height = `${diameter}px`;
          ripple.style.left = `${localX - diameter / 2}px`;
          ripple.style.top = `${localY - diameter / 2}px`;
          layer.appendChild(ripple);
          // Force style flush so the expansion transition always plays smoothly.
          void ripple.offsetWidth;
          ripple.classList.add("m3e-ripple--active");
        }
      }

      let released = false;
      const release = () => {
        if (released) return;
        released = true;
        window.removeEventListener("pointerup", release, true);
        window.removeEventListener("pointercancel", release, true);
        target.removeEventListener("pointerleave", release);

        const elapsed = performance.now() - pressedAt;
        const dwell = Math.max(0, MIN_PRESS_DWELL_MS - elapsed);

        window.setTimeout(() => {
          target.classList.remove("m3e-pressed");
          if (ripple) {
            const activeRipple = ripple;
            activeRipple.classList.add("m3e-ripple--fade");
            window.setTimeout(() => {
              const parent = activeRipple.parentElement;
              activeRipple.remove();
              if (parent?.classList.contains("m3e-ripple-layer") && parent.childElementCount === 0) {
                parent.remove();
              }
            }, RIPPLE_FADE_MS);
          }
        }, dwell);
      };

      window.addEventListener("pointerup", release, true);
      window.addEventListener("pointercancel", release, true);
      target.addEventListener("pointerleave", release);
    },
    { passive: true },
  );
}
