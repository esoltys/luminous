/** One-line status shown on a settings overview card and again as its detail modal's subtitle. */
export interface SettingsCardStatus {
  /** `ok` = working, `off` = not set up, `attention` = needs the user. Never a colour of its own. */
  kind: "ok" | "off" | "attention";
  text: string;
}
