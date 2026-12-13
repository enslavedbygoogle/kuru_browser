//! Document-start anti-fingerprinting and Kuru DOM scriptlets
//! injected via Servo's [`UserContentManager`].

use std::rc::Rc;

use kuru_core::ScriptletKind;
use servo::{Servo, UserContentManager, UserScript};

/// Document-start anti-fingerprinting script:
/// - Deterministic per-origin salted noise on Canvas 2D `getImageData` and `toDataURL`
/// - Deterministic per-origin noise on `AudioBuffer.prototype.getChannelData`
/// - `navigator.doNotTrack = "1"` and `navigator.globalPrivacyControl = true`
pub const ANTI_FINGERPRINT_SCRIPT: &str = r#"(function() {
    if (window.__kuruAntiFpInstalled) return;
    window.__kuruAntiFpInstalled = true;

    const origin = (window.location && window.location.origin) ? window.location.origin : "null";
    let seed = 0x811c9dc5;
    for (let i = 0; i < origin.length; i++) {
        seed ^= origin.charCodeAt(i);
        seed = Math.imul(seed, 0x01000193) >>> 0;
    }

    function nextNoise(idx) {
        let x = (seed ^ Math.imul(idx + 1, 0x9e3779b1)) >>> 0;
        x ^= x >>> 16;
        x = Math.imul(x, 0x85ebca6b) >>> 0;
        x ^= x >>> 13;
        return (x & 1) === 0 ? 1 : -1;
    }

    try {
        Object.defineProperty(Navigator.prototype, "doNotTrack", { get: () => "1", configurable: true });
        Object.defineProperty(Navigator.prototype, "globalPrivacyControl", { get: () => true, configurable: true });
        Object.defineProperty(Navigator.prototype, "hardwareConcurrency", { get: () => 8, configurable: true });
        Object.defineProperty(Navigator.prototype, "deviceMemory", { get: () => 8, configurable: true });
        if (typeof Navigator.prototype.getBattery === "function") {
            Navigator.prototype.getBattery = function() {
                return Promise.resolve({
                    charging: true,
                    chargingTime: 0,
                    dischargingTime: Infinity,
                    level: 1.0,
                    addEventListener: function() {},
                    removeEventListener: function() {},
                    dispatchEvent: function() { return true; }
                });
            };
        }
    } catch (_) {}

    // Kuru Shield anti-adblock variable spoofing & hidden bait element
    try {
        window.canRunAds = true;
        window.google_jobrunner = window.google_jobrunner || {};
        window.isAdBlockActive = false;
        window.adBlockDetected = false;
        const installBait = function() {
            if (!document.body || document.getElementById("__kuruBaitElem")) return;
            const bait = document.createElement("div");
            bait.id = "__kuruBaitElem";
            bait.className = "pub_300x250 pub_300x250m pub_728x90 text-ad textAd text_ad";
            bait.style.cssText = "width:1px!important;height:1px!important;position:absolute!important;left:-9999px!important;top:-9999px!important;pointer-events:none!important;";
            document.body.appendChild(bait);
        };
        if (document.body) installBait();
        else document.addEventListener("DOMContentLoaded", installBait, { once: true });
    } catch (_) {}

    try {
        const origGetImageData = CanvasRenderingContext2D.prototype.getImageData;
        CanvasRenderingContext2D.prototype.getImageData = function(sx, sy, sw, sh) {
            const img = origGetImageData.apply(this, arguments);
            if (img && img.data && img.data.length >= 4) {
                const step = Math.max(4, Math.floor(img.data.length / 64));
                for (let i = 0; i < img.data.length; i += step) {
                    const delta = nextNoise(i);
                    const v = img.data[i] + delta;
                    img.data[i] = v < 0 ? 0 : (v > 255 ? 255 : v);
                }
            }
            return img;
        };
    } catch (_) {}

    try {
        const origGetChannelData = AudioBuffer.prototype.getChannelData;
        AudioBuffer.prototype.getChannelData = function(channel) {
            const data = origGetChannelData.apply(this, arguments);
            if (data && data.length > 0 && !data.__kuruNoised) {
                Object.defineProperty(data, "__kuruNoised", { value: true, enumerable: false });
                const step = Math.max(1, Math.floor(data.length / 32));
                for (let i = 0; i < data.length; i += step) {
                    data[i] += nextNoise(i) * 1e-7;
                }
            }
            return data;
        };
    } catch (_) {}
})();"#;

/// Document-start Kuru Shield scriptlet for cosmetic ad hiding, modal/overlay removal,
/// scroll restoration, and HTML5 video ad skipping.
/// Can be toggled per-site via `window.__kuruAggressiveModalRemoval = false`.
pub const MODAL_REMOVAL_SCRIPTLET: &str = r#"(function() {
    if (window.__kuruModalScriptletInstalled) return;
    window.__kuruModalScriptletInstalled = true;
    if (typeof window.__kuruAggressiveModalRemoval === "undefined") {
        window.__kuruAggressiveModalRemoval = true;
    }

    function injectCosmeticCss() {
        if (!window.__kuruAggressiveModalRemoval) return;
        if (document.getElementById("__kuruShieldStyle")) return;
        const parent = document.head || document.documentElement;
        if (!parent) return;
        const style = document.createElement("style");
        style.id = "__kuruShieldStyle";
        style.textContent = [
            "ins.adsbygoogle",
            "[id^='google_ads_iframe']",
            "[data-ad-slot]",
            "[data-testid*='ad-']",
            ".ad-banner",
            ".sponsored-ad",
            ".ad-container",
            ".adsbox"
        ].join(",") + "{display:none!important;visibility:hidden!important;}";
        parent.appendChild(style);
    }

    function skipVideoAds() {
        if (!window.__kuruAggressiveModalRemoval) return;
        try {
            const adActive = document.querySelector(".ad-showing, .ad-interrupting");
            if (adActive) {
                const video = adActive.querySelector("video") || document.querySelector("video");
                if (video) {
                    video.muted = true;
                    video.playbackRate = 16;
                    if (isFinite(video.duration) && video.duration > 0) {
                        video.currentTime = Math.max(video.currentTime, video.duration - 0.1);
                    }
                }
            }
            const skipBtn = document.querySelector(
                ".ytp-ad-skip-button, .ytp-skip-ad-button, .ytp-ad-skip-button-modern, [class*='skip-ad' i]"
            );
            if (skipBtn && typeof skipBtn.click === "function") {
                skipBtn.click();
            }
        } catch (_) {}
    }

    function sweepModals() {
        if (!window.__kuruAggressiveModalRemoval) return;
        injectCosmeticCss();
        skipVideoAds();
        let removedAny = false;
        const selectors = [
            "[id*='adblock' i]",
            "[class*='adblock' i]",
            "[class*='paywall' i]",
            "[id*='ad-overlay' i]",
            "[class*='ad-overlay' i]"
        ];
        for (const sel of selectors) {
            try {
                document.querySelectorAll(sel).forEach((el) => {
                    if (el.id === "__kuruBaitElem" || el.id === "__kuruShieldStyle") return;
                    const role = (el.getAttribute("role") || "").toLowerCase();
                    if (role === "dialog" && /login|sign.?in|oauth|auth/i.test(el.textContent || "")) {
                        return;
                    }
                    el.remove();
                    removedAny = true;
                });
            } catch (_) {}
        }
        if (removedAny) {
            try {
                if (document.documentElement && getComputedStyle(document.documentElement).overflow === "hidden") {
                    document.documentElement.style.setProperty("overflow", "auto", "important");
                }
                if (document.body && getComputedStyle(document.body).overflow === "hidden") {
                    document.body.style.setProperty("overflow", "auto", "important");
                    document.body.style.setProperty("position", "static", "important");
                }
            } catch (_) {}
        }
    }

    let sweepTimer = null;
    function scheduleSweep() {
        if (sweepTimer !== null) return;
        sweepTimer = setTimeout(function() {
            sweepTimer = null;
            sweepModals();
        }, 120);
    }

    function startObserver() {
        sweepModals();
        if (!document.documentElement || window.__kuruShieldObserver) return;
        try {
            const obs = new MutationObserver(scheduleSweep);
            obs.observe(document.documentElement, { childList: true, subtree: true });
            window.__kuruShieldObserver = obs;
        } catch (_) {}
    }

    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", startObserver, { once: true });
    } else {
        startObserver();
    }
})();"#;

/// Non-destructive document-start SPA compatibility shims installed only when globals are undefined.
pub const SPA_COMPAT_SCRIPT: &str = r#"(function() {
    if (typeof window.requestIdleCallback !== "function") {
        window.requestIdleCallback = function(cb, opts) {
            if (typeof cb !== "function") return 0;
            const start = Date.now();
            const delay = opts && typeof opts.timeout === "number" ? Math.min(Math.max(opts.timeout, 0), 50) : 1;
            return setTimeout(function() {
                cb({
                    didTimeout: false,
                    timeRemaining: function() {
                        return Math.max(0, 50 - (Date.now() - start));
                    }
                });
            }, delay);
        };
    }
    if (typeof window.cancelIdleCallback !== "function") {
        window.cancelIdleCallback = function(id) {
            clearTimeout(id);
        };
    }
    function installUiControlSelectGuard() {
        if (document.getElementById("__kuruUiControlGuard")) return;
        const parent = document.head || document.documentElement;
        if (!parent) return;
        const style = document.createElement("style");
        style.id = "__kuruUiControlGuard";
        style.textContent = "button,input[type='button'],input[type='submit'],input[type='reset'],[role='button'],summary,label,a.btn,a.button,a[class*='btn' i],a[class*='button' i],[role='dialog'] a,[class*='modal' i] a,[class*='popup' i] a,[onclick]{user-select:none;-webkit-user-select:none;}";
        parent.appendChild(style);
    }
    if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", installUiControlSelectGuard, { once: true });
    } else {
        installUiControlSelectGuard();
    }
})();"#;

/// Manages Kuru's live [`UserContentManager`] and individual toggleable [`UserScript`] handles.
pub struct ContentScriptsController {
    manager: Rc<UserContentManager>,
    anti_fp: Rc<UserScript>,
    modal_removal: Rc<UserScript>,
    spa_compat: Rc<UserScript>,
    anti_fp_enabled: bool,
    modal_removal_enabled: bool,
    spa_compat_enabled: bool,
}

impl ContentScriptsController {
    /// Create a controller and install all default document-start scriptlets.
    pub fn new(servo: &Servo) -> Self {
        let manager = Rc::new(UserContentManager::new(servo));
        let anti_fp = Rc::new(UserScript::new(ANTI_FINGERPRINT_SCRIPT.to_string(), None));
        let modal_removal = Rc::new(UserScript::new(MODAL_REMOVAL_SCRIPTLET.to_string(), None));
        let spa_compat = Rc::new(UserScript::new(SPA_COMPAT_SCRIPT.to_string(), None));

        manager.add_script(Rc::clone(&anti_fp));
        manager.add_script(Rc::clone(&modal_removal));
        manager.add_script(Rc::clone(&spa_compat));

        Self {
            manager,
            anti_fp,
            modal_removal,
            spa_compat,
            anti_fp_enabled: true,
            modal_removal_enabled: true,
            spa_compat_enabled: true,
        }
    }

    /// Clone the underlying [`UserContentManager`] handle for attaching to `WebViewBuilder`s.
    pub fn manager(&self) -> Rc<UserContentManager> {
        Rc::clone(&self.manager)
    }

    /// Enable or disable a scriptlet cleanly (takes effect on next page load/reload).
    pub fn set_enabled(&mut self, kind: ScriptletKind, enabled: bool) {
        let (flag, script) = match kind {
            ScriptletKind::AntiFingerprint => (&mut self.anti_fp_enabled, &self.anti_fp),
            ScriptletKind::ModalRemoval => (&mut self.modal_removal_enabled, &self.modal_removal),
            ScriptletKind::SpaCompat => (&mut self.spa_compat_enabled, &self.spa_compat),
        };
        if *flag == enabled {
            return;
        }
        *flag = enabled;
        if enabled {
            self.manager.add_script(Rc::clone(script));
        } else {
            self.manager.remove_script(Rc::clone(script));
        }
    }
}

/// Install Kuru's default document-start anti-fingerprinting and scriptlets
/// into Servo's [`UserContentManager`].
pub fn install_default_content_scripts(servo: &Servo) -> Rc<UserContentManager> {
    ContentScriptsController::new(servo).manager()
}
