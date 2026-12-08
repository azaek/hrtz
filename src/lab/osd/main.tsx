import React, { useEffect, useRef, useState } from "react";
import ReactDOM from "react-dom/client";
import { Button, FluentProvider, Switch } from "@fluentui/react-components";
import {
  ArrowRepeatAll20Regular,
  BorderOutside20Regular,
  ArrowAutofitHeight20Regular,
  Pulse20Regular,
  ResizeLarge20Regular,
  Stack20Regular,
  Timer20Regular,
  TopSpeed20Regular,
} from "@fluentui/react-icons";
import { invoke } from "@tauri-apps/api/core";
import { Group, SettingCard } from "@/components";
import { NumberStepper } from "@/kit";
import { dark, light } from "@/theme";
import { setStatesTheme } from "@/states";
import { Picker } from "../Picker";
import "@/i18n";
import "../../base.css";
import "../../states.css";
import "../../shadcn.css";

// Dev only, in `pnpm dev:osd`: the native DPI pop-up's directions, shown for real by the app's own
// pop-up (`src-tauri/src/osd`). Pick one at the bottom, tune it on the cards, and press the
// mouse's DPI button or a sample here. The pick lasts until hrtz quits; nothing is saved.

type Style = "flyout" | "stages" | "large" | "hud";
type Design = { style: Style; size: number; radius: number; bottom: number; holdMs: number; replay: boolean };

const STYLES: { style: Style; name: string; note: string }[] = [
  { style: "flyout", name: "Flyout", note: "Today's pop-up, drawn natively: icon, value, detail." },
  { style: "stages", name: "Stages", note: "The flyout with a dot per stage (or profile), the current one in the accent." },
  { style: "large", name: "Large", note: "Bigger, on two lines: the value large, the detail under it." },
  { style: "hud", name: "HUD", note: "A tab in the in-game HUD's look, at the bottom of the screen." },
];

const START: Design = { style: "flyout", size: 100, radius: 8, bottom: 136, holdMs: 1200, replay: true };

function useSystemDark() {
  const query = window.matchMedia("(prefers-color-scheme: dark)");
  const [isDark, setDark] = useState(query.matches);
  useEffect(() => {
    const f = (e: MediaQueryListEvent) => setDark(e.matches);
    query.addEventListener("change", f);
    return () => query.removeEventListener("change", f);
  }, []);
  return isDark;
}

const sample = (kind: "dpi" | "polling" | "profile", stage?: number) => invoke("osd_sample", { kind, stage }).catch(console.error);

function Lab() {
  const isDark = useSystemDark();
  document.documentElement.dataset.theme = isDark ? "dark" : "light";
  setStatesTheme(isDark);
  const [design, setDesign] = useState<Design>(START);
  const pressing = useRef<ReturnType<typeof setInterval>>(undefined);
  const first = useRef(true);

  // Each change goes to the app, then shows the DPI so it can be seen at once.
  useEffect(() => {
    void invoke("osd_design", { design }).then(() => {
      if (first.current) first.current = false;
      else void sample("dpi");
    });
  }, [design]);

  const set = (patch: Partial<Design>) => setDesign((d) => ({ ...d, ...patch }));

  // Pressing the DPI button through four stages, a third of a second apart.
  const pressThrough = () => {
    clearInterval(pressing.current);
    let stage = 0;
    void sample("dpi", stage);
    pressing.current = setInterval(() => {
      stage += 1;
      if (stage > 3) return clearInterval(pressing.current);
      void sample("dpi", stage);
    }, 330);
  };

  const current = STYLES.findIndex((s) => s.style === design.style);
  return (
    <FluentProvider theme={isDark ? dark : light} className="provider" style={{ minHeight: "100vh", background: isDark ? "#202020" : "#f3f3f3" }}>
      <div style={{ padding: "20px 20px 96px", display: "grid", gap: 20 }}>
        <Group title={`${STYLES[current].name}: ${STYLES[current].note}`}>
          <SettingCard icon={<TopSpeed20Regular />} title="Show a sample" description="Or press the mouse's own buttons.">
            <div style={{ display: "flex", gap: 8 }}>
              <Button icon={<TopSpeed20Regular />} onClick={() => void sample("dpi")}>
                DPI
              </Button>
              <Button icon={<Pulse20Regular />} onClick={() => void sample("polling")}>
                Polling
              </Button>
              <Button icon={<Stack20Regular />} onClick={() => void sample("profile")}>
                Profile
              </Button>
            </div>
          </SettingCard>
          <SettingCard icon={<ArrowRepeatAll20Regular />} title="Press through stages" description="Four DPI changes, a third of a second apart.">
            <Button onClick={pressThrough}>Press</Button>
          </SettingCard>
        </Group>
        <Group title="Tune">
          <SettingCard icon={<ResizeLarge20Regular />} title="Size" description="Of the normal size, at the screen's own scaling.">
            <NumberStepper label="Size" value={design.size} min={70} max={200} step={10} unit="%" onChange={(size) => set({ size })} />
          </SettingCard>
          <SettingCard icon={<BorderOutside20Regular />} title="Corners" description="Windows 11 flyouts use 8 px. Not the HUD style.">
            <NumberStepper label="Corners" value={design.radius} min={0} max={24} step={1} unit="px" onChange={(radius) => set({ radius })} />
          </SettingCard>
          <SettingCard icon={<ArrowAutofitHeight20Regular />} title="From the bottom" description="From the screen's bottom edge to the pop-up's.">
            <NumberStepper label="From the bottom" value={design.bottom} min={24} max={600} step={8} unit="px" onChange={(bottom) => set({ bottom })} />
          </SettingCard>
          <SettingCard icon={<Timer20Regular />} title="On screen" description="Before it fades. Each new value starts it again.">
            <NumberStepper label="On screen" value={design.holdMs} min={400} max={4000} step={100} unit="ms" onChange={(holdMs) => set({ holdMs })} />
          </SettingCard>
          <SettingCard icon={<ArrowRepeatAll20Regular />} title="Replay on each change" description="Off, a new value changes in place while it's up.">
            <Switch checked={design.replay} onChange={(_, d) => set({ replay: d.checked })} />
          </SettingCard>
        </Group>
      </div>
      <Picker names={STYLES.map((s) => s.name)} current={current} onPick={(i) => set({ style: STYLES[i].style })} />
    </FluentProvider>
  );
}

const container = document.getElementById("root") as HTMLElement & { root?: ReactDOM.Root };
container.root ??= ReactDOM.createRoot(container);
container.root.render(
  <React.StrictMode>
    <Lab />
  </React.StrictMode>,
);
