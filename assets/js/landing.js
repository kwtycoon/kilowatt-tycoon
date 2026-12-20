// Native scroll snap handles the wheel and vertical touch gestures. The
// thumbnails and horizontal swipes move through the same sections.
(() => {
  const splash = document.getElementById("splash-page");
  const buttons = [...splash.querySelectorAll(".stops button")];
  const stops = buttons.map(button => document.getElementById(button.getAttribute("aria-controls")));
  const next = document.getElementById("next-stop");
  const label = splash.querySelector(".location span");
  let current = 0;

  function go(index) {
    stops[index]?.scrollIntoView({ block: "start" });
  }

  const observer = new IntersectionObserver(entries => {
    for (const entry of entries) {
      if (entry.intersectionRatio < .5) continue;
      current = stops.indexOf(entry.target);
      buttons.forEach((button, i) => {
        if (i === current) button.setAttribute("aria-current", "true");
        else button.removeAttribute("aria-current");
      });
      label.textContent = buttons[current].getAttribute("aria-label");
      const last = current === stops.length - 1;
      next.classList.toggle("back", last);
      const toCrew = stops[current + 1]?.id === "operators";
      const action = last ? "Back to top" :
        toCrew ? "Meet the crew" : current ? "Next site" : "Explore sites";
      next.querySelector("span").textContent = action;
      next.setAttribute("aria-label", action);
    }
  }, { root: splash, threshold: .5 });
  stops.forEach((stop, i) => {
    observer.observe(stop);
    buttons[i].onclick = () => go(i);
  });
  next.onclick = () => go((current + 1) % stops.length);

  let start;
  splash.addEventListener("touchstart", event => {
    start = event.touches.length === 1 ? event.touches[0] : null;
  }, { passive: true });
  splash.addEventListener("touchend", event => {
    if (!start) return;
    const end = event.changedTouches[0];
    const dx = end.clientX - start.clientX;
    const dy = end.clientY - start.clientY;
    if (Math.abs(dx) > Math.max(48, 2 * Math.abs(dy))) go(current - Math.sign(dx));
    start = null;
  }, { passive: true });
  splash.addEventListener("keydown", event => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    if (event.key === "ArrowRight") go(current + 1);
    if (event.key === "ArrowLeft") go(current - 1);
  });

  // Direct #play links skip the transition and start loading immediately.
  splash.addEventListener("click", event => {
    if (event.target.closest(".start")) document.body.classList.add("from-tour");
  });
  document.body.addEventListener("animationend", event => {
    if (event.animationName === "power-on") document.body.classList.remove("from-tour");
  });

  const result = document.getElementById("share-result");
  let clear;
  document.getElementById("share-game").onclick = async () => {
    const url = document.querySelector('link[rel="canonical"]').href;
    if (navigator.share) {
      try {
        await navigator.share({ title: "Kilowatt Tycoon", url });
        return;
      } catch (error) {
        if (error.name === "AbortError") return;
      }
    }
    try {
      await navigator.clipboard.writeText(url);
      result.textContent = "Link copied";
    } catch {
      result.textContent = url;
    }
    clearTimeout(clear);
    clear = setTimeout(() => { result.textContent = ""; }, 4500);
  };
})();
