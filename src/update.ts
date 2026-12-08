import { useEffect, useState } from "react";
import { api, on, type UpdateState } from "./api";
import { t } from "./i18n";

/** Where hrtz lives. */
export const REPO_URL = "https://github.com/azaek/hrtz";

const reasonOf = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * The self-update, as hrtz runs it in Rust (`updates.rs`), window or not: checked a little after
 * hrtz starts and every 6 hours after, on the release channel picked in Settings, a newer version
 * downloaded in the background, then a click here or in the tray to install it and restart. A
 * check you didn't ask for stays quiet when it fails; one you asked for says so.
 */
export function useUpdate() {
  const [state, setState] = useState<UpdateState>({ status: "idle" });

  useEffect(() => {
    // A change heard while the first read is out is newer than what it brings back.
    let heard = false;
    const off = on.updateState((s) => {
      heard = true;
      setState(s);
    });
    void api.updateState().then((s) => !heard && setState(s));
    return () => void off.then((f) => f());
  }, []);

  /** Installs the downloaded version and restarts into it. */
  const install = async () => {
    const version = state.status === "ready" ? state.version : "";
    try {
      await api.updateInstall();
    } catch (e) {
      // A click deserves an answer: say it failed. The download is kept for another try.
      throw new Error(t("Couldn't install {{version}}: {{reason}}", { version, reason: reasonOf(e) }));
    }
  };

  return { state, check: () => void api.updateCheck().catch(() => {}), install };
}
