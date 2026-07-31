(function () {
  if (window.__zedBrowserInit) return;
  window.__zedBrowserInit = true;

  const post = (type) => {
    try {
      window.ipc.postMessage(JSON.stringify({ type }));
    } catch (e) {}
  };

  const FAKE = "__zed_fake_fullscreen";
  const HAS_FAKE = "__zed_has_fake_fullscreen";

  function clearFake() {
    document.querySelectorAll("." + FAKE).forEach((el) => el.classList.remove(FAKE));
    document.documentElement.classList.remove(HAS_FAKE);
    document.dispatchEvent(new Event("fullscreenchange"));
    window.dispatchEvent(new Event("resize"));
  }
  window.__zedClearFake = clearFake;

  function enterFake(el) {
    el.classList.add(FAKE);
    document.documentElement.classList.add(HAS_FAKE);
    post("enterFullscreen");
    document.dispatchEvent(new Event("fullscreenchange"));
    window.dispatchEvent(new Event("resize"));
  }

  Element.prototype.requestFullscreen = function () {
    enterFake(this);
    return Promise.resolve();
  };
  Element.prototype.webkitRequestFullscreen = Element.prototype.requestFullscreen;

  Object.defineProperty(Document.prototype, "fullscreenElement", {
    get() {
      return document.querySelector("." + FAKE);
    },
    configurable: true,
  });
  Object.defineProperty(Document.prototype, "webkitFullscreenElement", {
    get() {
      return document.querySelector("." + FAKE);
    },
    configurable: true,
  });

  Object.defineProperty(Document.prototype, "fullscreenEnabled", {
    get: () => true,
    configurable: true,
  });
  Object.defineProperty(Document.prototype, "webkitFullscreenEnabled", {
    get: () => true,
    configurable: true,
  });

  if (window.HTMLVideoElement && HTMLVideoElement.prototype) {
    HTMLVideoElement.prototype.webkitEnterFullscreen = function () {
      enterFake(this);
    };
  }

  Document.prototype.exitFullscreen = function () {
    clearFake();
    post("exitFullscreen");
    return Promise.resolve();
  };
  Document.prototype.webkitExitFullscreen = Document.prototype.exitFullscreen;

  window.addEventListener(
    "keydown",
    (e) => {
      if (e.metaKey && e.shiftKey && e.key === "Enter") {
        e.preventDefault();
        post("toggleFullscreen");
      } else if (e.key === "Escape" && document.querySelector("." + FAKE)) {
        e.preventDefault();
        clearFake();
        post("exitFullscreen");
      } else if (e.key === "Escape") {
        post("exitFullscreen");
      }
    },
    true
  );

  function injectStyle() {
    const style = document.createElement("style");
    style.textContent =
      "." + FAKE + " { position: fixed !important; inset: 0 !important; " +
      "width: 100vw !important; height: 100vh !important; " +
      "z-index: 2147483647 !important; background: black !important; } " +
      "." + HAS_FAKE + " { overflow: hidden !important; }";
    (document.head || document.documentElement).appendChild(style);
  }
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", injectStyle);
  } else {
    injectStyle();
  }
})();
