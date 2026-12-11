//! LoopCraft in the browser.
//!
//! Runs the same [`loopcraft_ui_egui::LoopcraftApp`] as the desktop app through eframe's web
//! runner (wgpu: WebGPU where available, WebGL2 otherwise), with sound through Web Audio
//! ([`audio`]). Build with `trunk build --release` from this directory; see `docs/web.md`.
//!
//! Differences from the desktop app, for now: no file dialogs (so no open, save, import or
//! export), and no control channel (browsers can't listen on sockets).
//!
//! URL query flag: `?demo` opens the built-in demo song, like `loopcraft --demo`.
//! A start that fails is retried once on a fresh page (a GPU process that crashed recovers
//! with the next document); after that the page says why it stopped.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

#[cfg(target_arch = "wasm32")]
mod audio;

#[cfg(target_arch = "wasm32")]
mod web {
    use loopcraft_engine::Session;
    use loopcraft_ui_egui::LoopcraftApp;
    use wasm_bindgen::JsCast;

    const CANVAS_ID: &str = "loopcraft_canvas";
    /// The "Loading…" element; removed once the app runs, or turned into the error message.
    const LOADING_ID: &str = "loopcraft_loading";
    /// How many times the tab tries to start before it gives up and says why. A start that
    /// failed once often succeeds on a fresh page: a GPU process that crashed recovers with
    /// the next document, and a canvas left in a bad state starts over.
    const START_ATTEMPTS: u32 = 2;
    /// The sessionStorage key counting the starts this tab has tried.
    const ATTEMPTS_KEY: &str = "loopcraft.startAttempts";

    async fn run(document: &web_sys::Document) -> Result<(), String> {
        let canvas = document
            .get_element_by_id(CANVAS_ID)
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .ok_or_else(|| format!("missing <canvas id=\"{CANVAS_ID}\">"))?;
        let mut session = Session::default();
        let query = document.location().and_then(|l| l.search().ok()).unwrap_or_default();
        if query.trim_start_matches('?').split('&').any(|flag| flag == "demo")
            && let Err(e) = session.execute("file.openDemo", &serde_json::json!({}))
        {
            log::error!("demo song: {e}");
        }
        // The app runs silent (and says why in the console) without Web Audio.
        if let Err(e) = crate::audio::start(document, session.renderer.clone()) {
            log::warn!("no audio: {e:?}");
        }
        eframe::WebRunner::new()
            .start(canvas, eframe::WebOptions::default(), Box::new(move |_| Ok(Box::new(LoopcraftApp::new(session)))))
            .await
            .map_err(|e| format!("{e:?}"))
    }

    pub fn start() {
        eframe::WebLogger::init(log::LevelFilter::Info).ok();
        wasm_bindgen_futures::spawn_local(async {
            let Some(document) = web_sys::window().and_then(|w| w.document()) else {
                log::error!("no document");
                return;
            };
            let result = run(&document).await;
            if let Some(loading) = document.get_element_by_id(LOADING_ID) {
                match result {
                    Ok(()) => loading.remove(),
                    // Text, not HTML: the message may quote anything.
                    Err(e) => {
                        log::error!("failed to start: {e}");
                        if retry_on_fresh_page() {
                            return; // The page reloads; the loading element goes with it.
                        }
                        loading.set_text_content(Some(&format!(
                            "LoopCraft failed to start: {e}\n\
                            This browser could not create a WebGPU or WebGL2 surface.\n\
                            Try reloading the page, turning on hardware acceleration (Chrome: \
                            Settings ▸ System ▸ \"Use graphics acceleration when available\"), \
                            restarting the browser, or opening the page in another browser."
                        )));
                    }
                }
            }
        });
    }

    /// Counts this start in the tab's storage and reloads the page while the tab has not tried
    /// [`START_ATTEMPTS`] times yet. False when the browser keeps no storage (nothing to count
    /// with) or the tab has tried enough: then the page says why it stopped.
    fn retry_on_fresh_page() -> bool {
        let Some(storage) = web_sys::window().and_then(|w| w.session_storage().ok().flatten()) else {
            return false;
        };
        let tried: u32 = storage.get_item(ATTEMPTS_KEY).ok().flatten().and_then(|v| v.parse().ok()).unwrap_or(0);
        if tried + 1 >= START_ATTEMPTS || storage.set_item(ATTEMPTS_KEY, &(tried + 1).to_string()).is_err() {
            return false;
        }
        web_sys::window().is_some_and(|w| w.location().reload().is_ok())
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {
    web::start();
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    eprintln!("loopcraft-web only runs in the browser: build it with `trunk build --release` in apps/loopcraft-web");
}

#[cfg(test)]
mod tests {
    /// AGENTS.md: no hand-written JavaScript. Trunk injects the generated loader.
    #[test]
    fn the_page_has_no_script_of_its_own() {
        let html = include_str!("../index.html");
        assert!(!html.contains("<script"));
        assert!(html.contains("id=\"loopcraft_canvas\"") && html.contains("id=\"loopcraft_loading\""));
    }
}
