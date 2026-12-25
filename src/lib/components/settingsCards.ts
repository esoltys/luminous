/** One-line status shown on a settings overview card and again as its detail modal's subtitle. */
export interface SettingsCardStatus {
  /** `ok` = working, `off` = not set up, `attention` = needs the user. Never a colour of its own. */
  kind: "ok" | "off" | "attention";
  text: string;
  /** Set when the text says what to do first: the card shows it as a link that goes there. */
  onclick?: () => void;
}

/** Translates a key, filling `{placeholders}` from `params`. */
export type Translate = (key: string, params?: Record<string, string>) => string;

/** Picks the plural form of a counted string for `count`. */
export type PluralTranslate = (key: string, count: number) => string;
