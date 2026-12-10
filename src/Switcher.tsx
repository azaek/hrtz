import type { ComponentProps } from "react";
import {
  Badge,
  Body1,
  Body1Strong,
  Caption1,
  makeStyles,
  mergeClasses,
  Menu,
  MenuDivider,
  MenuItem,
  MenuItemRadio,
  MenuList,
  MenuPopover,
  MenuSplitGroup,
  MenuTrigger,
  ProgressBar,
  tokens,
} from "@fluentui/react-components";
import { Add16Regular, BatterySaverRegular, ChevronUpDown16Regular, Delete16Regular, MoreHorizontal16Regular } from "@fluentui/react-icons";
import { topRate, type DeviceState, type KnownMouse } from "./api";
import { BatteryIcon } from "./BatteryIcon";
import { MousePicture } from "./MousePicture";
import { seenAt } from "./format";
import { num, t } from "./i18n";
import { linkLabel } from "./links";
import { hzText } from "./rates";
import { artOf, supportOf } from "./models";
import { asleepOnPort, forgetMouse, pickMouse, restoreMouse, setInspecting, startFlow, toast, useMouse, useStore } from "./store";
import { FLYOUT_PADDING } from "./kit";

const useStyles = makeStyles({
  // The mouse anchors the pane: a raised card on the same surface as everything else. It's the
  // switcher's button too, with the rows' faint wash on hover.
  card: {
    display: "flex",
    flexDirection: "column",
    paddingBottom: tokens.spacingVerticalM,
    backgroundColor: "var(--card)",
    boxShadow: "0 0 0 1px var(--card-stroke)",
    borderRadius: tokens.borderRadiusXLarge,
    textAlign: "left",
    cursor: "pointer",
    ":hover": { backgroundImage: "linear-gradient(var(--nav-hover), var(--nav-hover))" },
    ":active": { backgroundImage: "linear-gradient(var(--nav-pressed), var(--nav-pressed))" },
  },
  art: {
    alignSelf: "center",
    margin: `${tokens.spacingVerticalM} 0 ${tokens.spacingVerticalXS}`,
    color: tokens.colorNeutralForeground3,
  },
  /** The card, with the "Not tested" or "Not supported yet" chip over its corner: beside the
   *  switcher's button, not in it. */
  cardWrap: { position: "relative" },
  untested: {
    position: "absolute",
    top: tokens.spacingVerticalS,
    right: tokens.spacingHorizontalS,
    padding: 0,
    border: "none",
    background: "none",
    cursor: "pointer",
    borderRadius: tokens.borderRadiusMedium,
  },
  device: {
    display: "flex",
    flexDirection: "column",
    gap: "2px",
    padding: `${tokens.spacingVerticalS} ${tokens.spacingHorizontalM} 0`,
  },
  modelRow: { display: "flex", alignItems: "center", justifyContent: "space-between", gap: tokens.spacingHorizontalS, minWidth: 0 },
  name: { display: "flex", alignItems: "center", gap: tokens.spacingHorizontalXS, minWidth: 0 },
  model: { overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  chevron: { flexShrink: 0, color: tokens.colorNeutralForeground3 },
  // Soft, like the rest of the shell: a light wash, no outline.
  rate: {
    flexShrink: 0,
    fontVariantNumeric: "tabular-nums",
    borderTopColor: "transparent",
    borderRightColor: "transparent",
    borderBottomColor: "transparent",
    borderLeftColor: "transparent",
  },
  rateIdle: { backgroundColor: tokens.colorSubtleBackgroundHover, color: tokens.colorNeutralForeground2 },
  // Up to two lines, so a longer translation ("Asleep · move to wake") isn't cut off; the dot
  // stays level with the first.
  linkState: { display: "flex", alignItems: "flex-start", gap: tokens.spacingHorizontalS, color: tokens.colorNeutralForeground3, minWidth: 0 },
  linkText: { display: "-webkit-box", WebkitLineClamp: 2, WebkitBoxOrient: "vertical", overflow: "hidden" },
  dot: {
    width: "8px",
    height: "8px",
    marginTop: `calc((${tokens.lineHeightBase200} - 8px) / 2)`,
    borderRadius: tokens.borderRadiusCircular,
    backgroundColor: tokens.colorNeutralForeground4,
    flexShrink: 0,
  },
  dotOk: { backgroundColor: tokens.colorPaletteGreenForeground1 },
  dotWarn: { backgroundColor: tokens.colorPaletteMarigoldForeground1 },
  battery: { display: "flex", flexDirection: "column", gap: tokens.spacingVerticalXS, marginTop: tokens.spacingVerticalM },
  batteryLine: { display: "flex", alignItems: "center", justifyContent: "space-between" },
  batteryNumber: { fontVariantNumeric: "tabular-nums" },
  batteryIcon: { fontSize: "20px", color: tokens.colorNeutralForeground2 },
  muted: { color: tokens.colorNeutralForeground3, fontVariantNumeric: "tabular-nums" },
  menuItem: { display: "grid", gridTemplateColumns: "44px minmax(0, 1fr)", alignItems: "center", gap: tokens.spacingHorizontalS, padding: "2px 0" },
  rowText: { display: "flex", flexDirection: "column", minWidth: 0 },
  thumb: { display: "flex", alignItems: "center", justifyContent: "center", width: "44px", color: tokens.colorNeutralForeground3 },
  // Fluent's auto-size keeps the flyout below the title bar and above the window's edge; the mice
  // scroll inside it, and "Connect a new mouse" stays in view under them.
  popover: { display: "flex", flexDirection: "column", overflowY: "hidden" },
  list: { minHeight: 0, flex: 1 },
  mice: { display: "flex", flexDirection: "column", gap: "4px", minHeight: 0, overflowY: "auto" },
});

/** "Connected · 8K receiver", or why it isn't. */
function linkText(d: DeviceState | null, lastSeen: number | undefined): [string, "ok" | "warn" | "off"] {
  if (!d) return [t("Plug in a receiver or cable"), "off"];
  if (!d.connected) return [lastSeen ? `${t("Not connected")} · ${seenAt(lastSeen)}` : t("Not connected"), "off"];
  if (!d.online) return [t("Asleep · move to wake"), "warn"];
  return [`${t("Connected")} · ${linkLabel(d)}`, "ok"];
}

/** 8000 → "8K", 500 → "500 Hz": how the rate reads on a badge. */
const rateBadge = (hz: number) => (hz >= 1000 ? `${num(hz / 1000)}K` : hzText(hz));

/** The polling rate the mouse is set to (as far as its connection carries), and whether the
 *  battery saver lowered it. */
function RateBadge({ d }: { d: DeviceState }) {
  const s = useStyles();
  const restore = useMouse()?.prefs.batterySaverRestore ?? null;
  const set = d.settings?.pollingHz;
  if (set === undefined) return null;
  const hz = Math.min(set, topRate(d.capabilities) ?? set);
  const saving = restore !== null && restore !== hz;
  const label = saving
    ? t("Lowered to {{rate}} by battery saver. Back to {{restore}} when charged.", { rate: hzText(hz), restore: hzText(restore) })
    : t("Polling at {{rate}}", { rate: hzText(hz) });
  return (
    <Badge
      className={mergeClasses(s.rate, !saving && s.rateIdle)}
      appearance="tint"
      shape="rounded"
      color={saving ? "warning" : "informative"}
      icon={saving ? <BatterySaverRegular /> : undefined}
      title={label}
      aria-label={label}
    >
      {rateBadge(hz)}
    </Badge>
  );
}

/** A model hrtz hasn't been tried on, or doesn't know yet: the chip opens Inspect a mouse at its
 *  check. */
function UntestedBadge({ d }: { d: DeviceState | null }) {
  const s = useStyles();
  const support = useStore((st) => (d?.connected ? supportOf(d.key, st.supported) : undefined));
  if (support !== "untested" && support !== "unknown") return null;
  const label =
    support === "untested"
      ? t("hrtz hasn't been tried on this model yet. Check it and send the report.")
      : t("hrtz doesn't know this model yet. Check it and request support.");
  return (
    <button className={s.untested} title={label} aria-label={label} onClick={() => setInspecting(true, d!.key)}>
      <Badge appearance="tint" shape="rounded" color="warning">
        {support === "untested" ? t("Not tested") : t("Not supported yet")}
      </Badge>
    </button>
  );
}

/** The mouse the window shows, as the pane's card: its picture, how it's connected, its battery. */
function MouseCard({ d, ...rest }: { d: DeviceState | null } & ComponentProps<"div">) {
  const s = useStyles();
  const lowAt = useStore((st) => st.prefs?.lowBatteryPercent ?? 15);
  const lastSeen = useStore((st) => st.mice.find((m) => m.key === d?.key)?.lastSeen);
  const [text, tone] = linkText(d, lastSeen);
  const b = d?.connected ? d.battery : null;
  return (
    <div className={s.card} role="button" tabIndex={0} {...rest}>
      <div className={s.art}>
        <MousePicture image={artOf(d?.key, d?.variant)?.image} width={176} />
      </div>
      <div className={s.device}>
        <div className={s.modelRow}>
          <span className={s.name}>
            <Body1Strong className={s.model}>{d?.model ?? t("No mouse connected")}</Body1Strong>
            <ChevronUpDown16Regular className={s.chevron} />
          </span>
          {d?.connected && <RateBadge d={d} />}
        </div>
        <div className={s.linkState}>
          <span className={mergeClasses(s.dot, tone === "ok" && s.dotOk, tone === "warn" && s.dotWarn)} aria-hidden />
          <Caption1 className={s.linkText}>{text}</Caption1>
        </div>
        {b && d && (
          <div className={s.battery}>
            <div className={s.batteryLine}>
              <Body1
                className={s.batteryNumber}
                title={b.charging ? t("Estimated. The mouse reads {{percent}}% while charging, which runs high.", { percent: num(b.rawLevel) }) : undefined}
              >
                <strong>{num(b.level)}%</strong> {t("battery")}
              </Body1>
              <BatteryIcon level={b.level} charging={b.charging} className={s.batteryIcon} />
            </div>
            <ProgressBar
              value={b.level / 100}
              color={b.charging ? "brand" : b.level <= lowAt ? "error" : b.level <= lowAt * 2 ? "warning" : "success"}
              aria-label={t("Battery level")}
            />
            <Caption1 className={s.muted}>
              {[
                b.charging ? t("Charging") : null,
                b.millivolts > 0 ? t("{{volts}} V", { volts: num(b.millivolts / 1000, { minimumFractionDigits: 2, maximumFractionDigits: 2 }) }) : null,
                d.firmware ? t("firmware {{version}}", { version: d.firmware }) : null,
              ]
                .filter(Boolean)
                .join(" · ")}
            </Caption1>
          </div>
        )}
      </div>
    </div>
  );
}

/** One line under a mouse's name in the list: battery and connection, or when it was last seen. */
function brief(m: KnownMouse, live: DeviceState | undefined, inUse: boolean): string {
  if (!live?.connected) return `${t("Not connected")} · ${seenAt(m.lastSeen)}`;
  if (!live.online) return t("Asleep");
  const parts = [live.battery ? `${num(live.battery.level)}%` : null, linkLabel(live), inUse ? t("in use") : null];
  return parts.filter(Boolean).join(" · ");
}

/**
 * The pane's card, and the switcher: it opens a list of every mouse hrtz knows (picture, name,
 * battery and connection, or when it was last seen), the one shown checked, then "Connect a new
 * mouse". Decided in the shell lab (DECISIONS.md, "Several mice").
 */
export function Switcher() {
  const s = useStyles();
  const device = useStore((st) => st.device);
  const devices = useStore((st) => st.devices);
  const mice = useStore((st) => st.mice);
  const inUse = useStore((st) => st.status.inUse);
  const quiet = useStore((st) => st.status.quietPorts);
  const remove = async (key: string) => {
    const gone = await forgetMouse(key);
    if (gone) toast(t("Removed {{model}}.", { model: gone.model }), "info", { label: t("Undo"), run: () => void restoreMouse(gone) });
  };
  return (
    <Menu
      positioning={{ position: "below", align: "start", offset: 4, matchTargetSize: "width", autoSize: "height", overflowBoundaryPadding: FLYOUT_PADDING }}
      checkedValues={{ mouse: device?.key ? [device.key] : [] }}
      onCheckedValueChange={(_, d) => d.checkedItems[0] && pickMouse(d.checkedItems[0])}
    >
      <div className={s.cardWrap}>
        <MenuTrigger disableButtonEnhancement>
          <MouseCard d={device} aria-label={t("Switch mouse")} />
        </MenuTrigger>
        <UntestedBadge d={device} />
      </div>
      <MenuPopover className={s.popover}>
        <MenuList className={s.list}>
          <div className={s.mice}>
            {mice.map((m) => {
              const asleep = asleepOnPort(m, quiet);
              const row = (
                <MenuItemRadio key={m.key} name="mouse" value={m.key}>
                  <span className={s.menuItem}>
                    <span className={s.thumb}>
                      <MousePicture image={artOf(m.key, m.last?.variant)?.image} width={44} />
                    </span>
                    <span className={s.rowText}>
                      <Body1 className={s.model}>{m.model}</Body1>
                      <Caption1 className={mergeClasses(s.muted, s.model)}>
                        {asleep ? t("Asleep") : brief(m, devices[m.key], inUse === m.key && mice.length > 1)}
                      </Caption1>
                    </span>
                  </span>
                </MenuItemRadio>
              );
              // An unplugged mouse can be removed from here too, as from Settings, with Undo.
              if (devices[m.key]?.connected || asleep) return row;
              return (
                <MenuSplitGroup key={m.key}>
                  {row}
                  <Menu>
                    <MenuTrigger disableButtonEnhancement>
                      <MenuItem aria-label={t("{{name}} actions", { name: m.model })} submenuIndicator={<MoreHorizontal16Regular />} />
                    </MenuTrigger>
                    <MenuPopover>
                      <MenuList>
                        <MenuItem icon={<Delete16Regular />} onClick={() => void remove(m.key)}>
                          {t("Remove")}
                        </MenuItem>
                      </MenuList>
                    </MenuPopover>
                  </Menu>
                </MenuSplitGroup>
              );
            })}
          </div>
          {mice.length > 0 && <MenuDivider />}
          <MenuItem icon={<Add16Regular />} onClick={() => startFlow("add")}>
            {t("Connect a new mouse")}
          </MenuItem>
        </MenuList>
      </MenuPopover>
    </Menu>
  );
}
