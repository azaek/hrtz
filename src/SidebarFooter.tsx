import { Button, makeStyles, Spinner, tokens } from "@fluentui/react-components";
import { ArrowClockwise16Regular, ArrowSync16Regular, Checkmark16Regular, Warning16Regular } from "@fluentui/react-icons";
import { openUrl } from "@tauri-apps/plugin-opener";
import { num, t } from "@/i18n";
import { IconButton } from "@/kit";
import { toast } from "@/store";
import { REPO_URL, useUpdate } from "./update";

const useStyles = makeStyles({
  // Pinned to the bottom of the sidebar, under the pages.
  row: {
    display: "flex",
    alignItems: "center",
    justifyContent: "space-between",
    gap: tokens.spacingHorizontalS,
    marginTop: "auto",
  },
  // Ghost, in the nav rows' weight, its icon centred under theirs.
  // It gives way to the GitHub button, and its label ends in "…" where a language's runs long.
  update: {
    paddingLeft: "14px",
    fontWeight: tokens.fontWeightRegular,
    color: tokens.colorNeutralForeground2,
    minWidth: 0,
  },
  label: { minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" },
  // In the text's colour: the accent only marks what's in use.
  spin: { backgroundColor: tokens.colorNeutralStroke2, color: tokens.colorNeutralForeground2 },
  // The soft marker What's new uses for something not seen yet.
  dot: {
    width: "6px",
    height: "6px",
    marginLeft: tokens.spacingHorizontalS,
    borderRadius: tokens.borderRadiusCircular,
    backgroundColor: "var(--accent)",
    flexShrink: 0,
  },
});

/** GitHub's mark (Octicons' mark-github, MIT), drawn in the text colour. */
function GitHubMark() {
  return (
    <svg viewBox="0 0 16 16" width={16} height={16} fill="currentColor" aria-hidden>
      <path d="M8 0c4.42 0 8 3.58 8 8a8.013 8.013 0 0 1-5.45 7.59c-.4.08-.55-.17-.55-.38 0-.27.01-1.13.01-2.2 0-.75-.25-1.23-.54-1.48 1.78-.2 3.65-.88 3.65-3.95 0-.88-.31-1.59-.82-2.15.08-.2.36-1.02-.08-2.12 0 0-.67-.22-2.2.82-.64-.18-1.32-.27-2-.27-.68 0-1.36.09-2 .27-1.53-1.03-2.2-.82-2.2-.82-.44 1.1-.16 1.92-.08 2.12-.51.56-.82 1.28-.82 2.15 0 3.06 1.86 3.75 3.64 3.95-.23.2-.44.55-.51 1.07-.46.21-1.61.55-2.33-.66-.15-.24-.6-.83-1.23-.82-.67.01-.27.38.01.53.34.19.73.9.82 1.13.16.45.68 1.31 2.69.94 0 .67.01 1.3.01 1.49 0 .21-.15.45-.55.38A7.995 7.995 0 0 1 0 8c0-4.42 3.58-8 8-8Z" />
    </svg>
  );
}

/**
 * The bottom of the sidebar: updates, and hrtz on GitHub. A newer version downloads quietly, then
 * the button turns into "Restart to update", which installs it and restarts hrtz.
 */
export function SidebarFooter() {
  const s = useStyles();
  const { state, check, install } = useUpdate();
  const open = (url: string) => void openUrl(url).catch(() => {});

  const [label, icon, title] =
    state.status === "checking"
      ? [t("Checking…"), <Spinner size="extra-tiny" spinner={{ className: s.spin }} />, undefined]
      : state.status === "current"
        ? [t("Up to date"), <Checkmark16Regular />, undefined]
        : state.status === "failed"
          ? [t("Couldn't check"), <Warning16Regular />, state.reason]
          : state.status === "downloading"
            ? [
                // The version only in the tooltip: an experimental one's is too long for the sidebar.
                state.total
                  ? t("Downloading update · {{percent}}%", { percent: num(Math.round((state.received / state.total) * 100)) })
                  : t("Downloading update…"),
                <Spinner size="extra-tiny" spinner={{ className: s.spin }} />,
                t("Downloading {{version}}…", { version: state.version }),
              ]
            : state.status === "ready"
              ? [t("Restart to update"), <ArrowClockwise16Regular />, t("Installs {{version}} and restarts hrtz", { version: state.version })]
              : state.status === "installing"
                ? [t("Updating…"), <Spinner size="extra-tiny" spinner={{ className: s.spin }} />, undefined]
                : [t("Check for updates"), <ArrowSync16Regular />, undefined];
  const waiting = state.status === "checking" || state.status === "downloading" || state.status === "installing";

  return (
    <div className={s.row}>
      <Button
        appearance="subtle"
        className={s.update}
        icon={icon}
        title={title}
        disabled={waiting}
        onClick={() => (state.status === "ready" ? void install().catch((e: Error) => toast(e.message, "error")) : void check())}
      >
        <span className={s.label}>{label}</span>
        {state.status === "ready" && <span aria-hidden className={s.dot} />}
      </Button>
      <IconButton appearance="subtle" icon={<GitHubMark />} label={t("hrtz on GitHub")} onClick={() => open(REPO_URL)} />
    </div>
  );
}
