// A dev build with the pop-up lab open beside the app: `pnpm dev:osd`. The lab (lab-osd.html)
// picks the native DPI pop-up's look and tunes it, and the real pop-up shows it, for a sample or
// the mouse's own buttons.
import { spawnSync } from "node:child_process";

const env = { ...process.env, HRTZ_LAB: "osd" };
const run = spawnSync("pnpm", ["tauri", "dev"], { stdio: "inherit", shell: true, env });
process.exit(run.status ?? 1);
