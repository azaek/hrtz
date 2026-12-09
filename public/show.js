// Asks hrtz to show the main window now that the splash can paint (index.html runs this after the
// splash's stylesheet has loaded), so the window never opens blank while its web view starts.
// A plain script from public/, not a module, so it runs before the app's bundle has loaded.
window.__TAURI_INTERNALS__?.invoke("show_window").catch(() => {});
