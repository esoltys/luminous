import { invoke } from "@tauri-apps/api/core";
import { TOAST_DURATION_MS } from "../constants";
import { i18n } from "./i18n.svelte";

type ToastVariant = "info" | "error" | "success" | "milestone" | "warning" | "task";

/** Icon shown on a milestone toast; `sparkle` when none is given. */
type MilestoneIcon = "star" | "sparkle";

/**
 * What a notification is about, as the user sees it: the unit they can turn off or
 * reprioritise. Plain `toastStore.show()` calls are "confirmations" (feedback on
 * something the user just did); a source that raises notifications on its own takes
 * a typed channel with `toastStore.channel(type)`.
 */
export type NotificationType =
  "confirmations" | "library" | "tasks" | "devices" | "playback" | "celebrations";

export const NOTIFICATION_TYPES: readonly NotificationType[] = [
  "confirmations",
  "library",
  "tasks",
  "devices",
  "playback",
  "celebrations",
];

/**
 * How the user wants a notification type shown:
 * - `default`: as the caller asked (stays until dismissed unless given a duration);
 * - `high`: always stays until dismissed;
 * - `low`: always auto-dismisses (a running task stays until it finishes);
 * - `off`: not shown.
 * Errors and warnings ignore the preference, so a failure can't be hidden by accident.
 */
export type NotificationPreference = "default" | "high" | "low" | "off";

const NOTIFICATION_PREFERENCES: readonly NotificationPreference[] = [
  "default",
  "high",
  "low",
  "off",
];

const PREFERENCES_SETTING_KEY = "notification_preferences";
const BATCH_WAITS_SETTING_KEY = "notification_batch_waits";

/**
 * Types whose notifications the user can ask to see less often. Confirmations answer a
 * click, tasks show live progress and celebrations are rare, so none of those wait.
 */
export const BATCHABLE_TYPES: readonly NotificationType[] = ["library", "devices", "playback"];

/** Seconds a batchable type waits to group its notifications; 0 is "right away". */
export const BATCH_WAIT_OPTIONS_S = [0, 10, 60, 300] as const;
export type BatchWaitSeconds = (typeof BATCH_WAIT_OPTIONS_S)[number];

/** How far past its wait a still-busy source's batch may be held before it shows anyway. */
const MAX_SETTLE_OVERRUN_MS = 30_000;

/**
 * One kind of summarised notification, e.g. "N files moved". Reports of the same kind
 * (same type, `summaryKey` and `vars`) are added up and shown as one toast.
 */
interface ReportKind {
  /** Plural i18n key; it receives the summed `count`. */
  summaryKey: string;
  vars?: Record<string, string | number>;
  variant?: ToastVariant;
  durationMs?: number;
  /** Quiet time the source needs before its burst is complete; the floor even at "right away". */
  settleMs?: number;
}

interface PendingReport {
  key: string;
  type: NotificationType;
  kind: ReportKind;
  total: number;
  firstAt: number;
  lastAt: number;
  timer?: ReturnType<typeof setTimeout>;
}

// Spelled out, not built from the type, so the keys stay greppable.
const TYPE_TEXT_KEYS: Record<NotificationType, { label: string; hint: string }> = {
  confirmations: {
    label: "notifications.typeConfirmations",
    hint: "notifications.typeConfirmationsHint",
  },
  library: { label: "notifications.typeLibrary", hint: "notifications.typeLibraryHint" },
  tasks: { label: "notifications.typeTasks", hint: "notifications.typeTasksHint" },
  devices: { label: "notifications.typeDevices", hint: "notifications.typeDevicesHint" },
  playback: { label: "notifications.typePlayback", hint: "notifications.typePlaybackHint" },
  celebrations: {
    label: "notifications.typeCelebrations",
    hint: "notifications.typeCelebrationsHint",
  },
};

/** Localised name of a notification type, e.g. "Library changes". */
export function notificationTypeLabel(type: NotificationType): string {
  return i18n.t(TYPE_TEXT_KEYS[type].label);
}

/** Localised one-line description of what a notification type covers. */
export function notificationTypeHint(type: NotificationType): string {
  return i18n.t(TYPE_TEXT_KEYS[type].hint);
}

const BATCH_WAIT_TEXT_KEYS: Record<BatchWaitSeconds, string> = {
  0: "notifications.batchWaitNone",
  10: "notifications.batchWait10s",
  60: "notifications.batchWait1m",
  300: "notifications.batchWait5m",
};

/** Localised name of a batching wait, e.g. "Group every minute". */
export function batchWaitLabel(seconds: BatchWaitSeconds): string {
  return i18n.t(BATCH_WAIT_TEXT_KEYS[seconds]);
}

export interface ToastAction {
  label: string;
  onClick: () => void;
  /** Shown before the label; `refresh` marks a retry or restart. */
  icon?: "refresh";
}

interface ToastTaskData {
  taskId: string;
  taskName: string;
  status: "running" | "done" | "failed";
  current?: number;
  total?: number;
  progress?: number;
  completedText?: string;
  error?: string;
}

interface ToastMessage {
  id: number;
  text: string;
  /** An error's own text: not shown, but copied along with `text`. */
  detail?: string;
  variant: ToastVariant;
  type: NotificationType;
  url?: string;
  action?: ToastAction;
  /** Runs when the user closes the toast, not when it times out or is filtered out. */
  onClose?: () => void;
  task?: ToastTaskData;
  milestoneIcon?: MilestoneIcon;
  /** Whether the toast is currently counting down to dismiss itself (after preferences). */
  autoDismisses: boolean;
  /** The caller's own lifetime for the toast's current state; preferences may override it. */
  requestedDurationMs?: number;
  /** Store-owned notices (e.g. "turned off, Undo") that preferences never apply to. */
  isSystemNotice?: boolean;
  /** How many earlier toasts of this type were folded into this one ("+N more"). */
  moreCount?: number;
  /** Until when (epoch ms) later plain toasts of the type fold into this one. */
  mergeableUntil?: number;
}

/** The subset of the store a notification source needs, with its type bound. */
interface ToastChannel {
  /** Show a toast; it stays until dismissed unless `durationMs` is given (or a preference says otherwise). */
  show(
    text: string,
    variant?: ToastVariant,
    durationMs?: number,
    url?: string,
    action?: ToastAction,
    onClose?: () => void,
  ): number;
  /**
   * Start a long-lived toast for an in-progress batch operation (e.g. processing many
   * songs): call `toastStore.updateBatch` as it advances and `finishBatch` once it
   * completes, so the whole operation reads as one notification instead of a toast per
   * item (#233).
   */
  startBatch(text: string, variant?: ToastVariant): number;
  /** Collapse a batch toast into its completion message, which then auto-dismisses. */
  finishBatch(id: number, text: string, variant?: ToastVariant, durationMs?: number): void;
  /**
   * Report `count` occurrences of `kind`. Reports are held for the type's batching wait
   * (and the kind's `settleMs`), then shown as one summed toast. Never use it for errors.
   */
  report(kind: ReportKind, count?: number): void;
  /** An error that stays until dismissed; `detail` is copied with it but not shown. */
  error(text: string, detail?: string, action?: ToastAction): number;
}

class ToastStore {
  messages = $state<ToastMessage[]>([]);
  /** Per-type preferences; a type missing here is `default`. */
  preferences = $state<Partial<Record<NotificationType, NotificationPreference>>>({});
  /** Per-type batching waits in seconds; a type missing here is 0 ("right away"). */
  batchWaits = $state<Partial<Record<NotificationType, BatchWaitSeconds>>>({});
  private nextId = 0;
  private timers = new Map<number, ReturnType<typeof setTimeout>>();
  private pendingReports = new Map<string, PendingReport>();

  batchWaitFor(type: NotificationType): BatchWaitSeconds {
    return BATCHABLE_TYPES.includes(type) ? (this.batchWaits[type] ?? 0) : 0;
  }

  /** Set how long `type` waits to group notifications, reschedule what it holds, and save it. */
  setBatchWait(type: NotificationType, seconds: BatchWaitSeconds) {
    if (!BATCHABLE_TYPES.includes(type)) return;
    this.batchWaits = { ...this.batchWaits, [type]: seconds };
    for (const pending of this.pendingReports.values()) {
      if (pending.type === type) this.schedule(pending);
    }
    invoke("set_app_setting", {
      key: BATCH_WAITS_SETTING_KEY,
      value: JSON.stringify(this.batchWaits),
    }).catch((err) => console.error("Failed to save notification batch waits:", err));
  }

  private report(type: NotificationType, kind: ReportKind, count: number) {
    if (count <= 0) return;
    const key = `${type}\u0000${kind.summaryKey}\u0000${JSON.stringify(kind.vars ?? {})}`;
    const now = Date.now();
    const pending = this.pendingReports.get(key);
    if (pending) {
      pending.total += count;
      pending.lastAt = now;
      this.schedule(pending);
      return;
    }
    const fresh: PendingReport = { key, type, kind, total: count, firstAt: now, lastAt: now };
    this.pendingReports.set(key, fresh);
    this.schedule(fresh);
  }

  /** Show `pending` once its wait has passed and its source has settled (capped), or now if both are 0. */
  private schedule(pending: PendingReport) {
    if (pending.timer) clearTimeout(pending.timer);
    const waitMs = this.batchWaitFor(pending.type) * 1000;
    const due = Math.min(
      Math.max(pending.firstAt + waitMs, pending.lastAt + (pending.kind.settleMs ?? 0)),
      pending.firstAt + waitMs + MAX_SETTLE_OVERRUN_MS,
    );
    const delay = due - Date.now();
    if (delay <= 0) this.flush(pending);
    else pending.timer = setTimeout(() => this.flush(pending), delay);
  }

  private flush(pending: PendingReport) {
    if (pending.timer) clearTimeout(pending.timer);
    this.pendingReports.delete(pending.key);
    const { summaryKey, vars, variant = "success", durationMs } = pending.kind;
    this.add(
      pending.type,
      { text: i18n.plural(summaryKey, pending.total, vars ?? {}), variant },
      durationMs,
    );
  }

  /**
   * Show a channel toast. While `type` has a batching wait, a plain toast (no link,
   * action, error or warning) folds into the newest one still inside its wait, which
   * takes the new text and counts one more ("+N more"); the returned id is that toast's.
   */
  private showPlain(
    type: NotificationType,
    fields: Pick<ToastMessage, "text" | "variant" | "url" | "action" | "onClose">,
    durationMs?: number,
  ): number {
    const waitMs = this.batchWaitFor(type) * 1000;
    const foldable =
      waitMs > 0 &&
      !fields.url &&
      !fields.action &&
      fields.variant !== "error" &&
      fields.variant !== "warning";
    if (!foldable) return this.add(type, fields, durationMs);

    const now = Date.now();
    const target = this.messages.findLast(
      (m) =>
        m.type === type &&
        followsPreferences(m) &&
        m.mergeableUntil !== undefined &&
        m.mergeableUntil > now,
    );
    if (!target) return this.add(type, { ...fields, mergeableUntil: now + waitMs }, durationMs);
    target.text = fields.text;
    target.variant = fields.variant;
    target.moreCount = (target.moreCount ?? 0) + 1;
    target.requestedDurationMs = durationMs;
    this.applyPolicy(target);
    return target.id;
  }

  /** A handle that raises notifications of `type`; see `NotificationType`. */
  channel(type: NotificationType): ToastChannel {
    return {
      show: (text, variant = "info", durationMs, url, action, onClose) =>
        this.showPlain(type, { text, variant, url, action, onClose }, durationMs),
      report: (kind, count = 1) => this.report(type, kind, count),
      error: (text, detail, action) => this.add(type, { text, detail, action, variant: "error" }),
      startBatch: (text, variant = "info") => this.add(type, { text, variant }),
      finishBatch: (id, text, variant = "success", durationMs = TOAST_DURATION_MS) => {
        const msg = this.messages.find((m) => m.id === id);
        if (!msg) {
          this.add(type, { text, variant }, durationMs);
          return;
        }
        msg.text = text;
        msg.variant = variant;
        msg.requestedDurationMs = durationMs;
        this.applyPolicy(msg);
      },
    };
  }

  /** Backs the store's own `show`/`startBatch`/`finishBatch`. */
  private readonly confirmations = this.channel("confirmations");

  preferenceFor(type: NotificationType): NotificationPreference {
    return this.preferences[type] ?? "default";
  }

  /**
   * Set how `type` is shown from now on, apply it to the toasts already on screen, and
   * save it. Saving is fire-and-forget: a failed write is logged, never surfaced.
   */
  setPreference(type: NotificationType, preference: NotificationPreference) {
    this.preferences = { ...this.preferences, [type]: preference };
    this.applyPreferences();
    invoke("set_app_setting", {
      key: PREFERENCES_SETTING_KEY,
      value: JSON.stringify(this.preferences),
    }).catch((err) => console.error("Failed to save notification preferences:", err));
  }

  /**
   * Turn `type` off and replace its toasts with one short notice offering Undo, which
   * restores the preference the type had before.
   */
  turnOff(type: NotificationType) {
    const previous = this.preferenceFor(type);
    this.setPreference(type, "off");
    const noticeId = this.add(
      type,
      {
        text: i18n.t("notifications.turnedOff", { type: notificationTypeLabel(type) }),
        variant: "info",
        isSystemNotice: true,
        action: {
          label: i18n.t("notifications.undo"),
          onClick: () => {
            this.dismiss(noticeId);
            this.setPreference(type, previous);
          },
        },
      },
      TOAST_DURATION_MS,
    );
  }

  /**
   * Whether saved preferences have been applied (or failed to load). The toast stack
   * paints nothing until then: a toast raised earlier at startup is kept, and filtered
   * by the user's preferences before it can ever show.
   */
  preferencesLoaded = $state(false);

  /** Restore saved preferences, apply them to any toasts raised so far, then let toasts paint. */
  async loadPreferences() {
    try {
      const settings = await invoke<Record<string, string>>("get_all_app_settings");
      // A choice the user made while this was loading is newer than the saved one.
      this.preferences = {
        ...parseTypeMap(
          settings?.[PREFERENCES_SETTING_KEY],
          NOTIFICATION_TYPES,
          NOTIFICATION_PREFERENCES,
        ),
        ...this.preferences,
      };
      this.batchWaits = {
        ...parseTypeMap(settings?.[BATCH_WAITS_SETTING_KEY], BATCHABLE_TYPES, BATCH_WAIT_OPTIONS_S),
        ...this.batchWaits,
      };
      for (const pending of this.pendingReports.values()) this.schedule(pending);
      this.applyPreferences();
    } catch (err) {
      console.error("Failed to load notification preferences:", err);
    } finally {
      this.preferencesLoaded = true;
    }
  }

  /**
   * Start or update a long-lived task notification in the toast stack.
   * Stays visible until completion.
   */
  startTask(options: {
    taskId: string;
    text: string;
    taskName?: string;
    total?: number;
    current?: number;
    progress?: number;
  }): number {
    const existing = this.messages.find((m) => m.task?.taskId === options.taskId);
    const progress =
      typeof options.progress === "number"
        ? options.progress
        : typeof options.current === "number" &&
            typeof options.total === "number" &&
            options.total > 0
          ? options.current / options.total
          : undefined;

    const taskName =
      options.taskName ||
      existing?.task?.taskName ||
      options.text.replace(/\s*\([^)]*\)\s*(\.{3}|…|\.)?\s*$/, "").trim() ||
      options.text;

    const task: ToastTaskData = {
      taskId: options.taskId,
      taskName,
      status: "running",
      current: options.current,
      total: options.total,
      progress,
    };

    if (existing) {
      existing.text = options.text;
      existing.variant = "task";
      existing.task = task;
      existing.requestedDurationMs = undefined;
      this.applyPolicy(existing);
      return existing.id;
    }

    return this.add("tasks", { text: options.text, variant: "task", task });
  }

  /** Update an in-flight task notification's progress or text. */
  updateTask(
    taskId: string,
    updates: {
      text?: string;
      current?: number;
      total?: number;
      progress?: number;
    },
  ) {
    const msg = this.messages.find((m) => m.task?.taskId === taskId);
    if (!msg || !msg.task) return;
    if (updates.text) msg.text = updates.text;
    const current = updates.current !== undefined ? updates.current : msg.task.current;
    const total = updates.total !== undefined ? updates.total : msg.task.total;
    let progress = updates.progress;
    if (
      progress === undefined &&
      typeof current === "number" &&
      typeof total === "number" &&
      total > 0
    ) {
      progress = current / total;
    }
    msg.task = {
      ...msg.task,
      current,
      total,
      progress: progress !== undefined ? Math.max(0, Math.min(1, progress)) : msg.task.progress,
    };
    this.messages = [...this.messages];
  }

  /**
   * Complete a task notification, transitioning it into the success/done state.
   */
  completeTask(taskId: string, completedText?: string, durationMs?: number) {
    const msg = this.messages.find((m) => m.task?.taskId === taskId);
    if (!msg || !msg.task) {
      if (completedText && completedText !== "Done") {
        this.add("tasks", { text: completedText, variant: "success" }, durationMs);
      }
      return;
    }
    msg.task = {
      ...msg.task,
      status: "done",
      progress: 1,
      completedText:
        completedText && completedText !== "Done" ? completedText : msg.task.completedText,
    };
    msg.variant = "task";
    msg.requestedDurationMs = durationMs;
    this.messages = [...this.messages];
    this.applyPolicy(msg);
  }

  /**
   * Mark a task notification as failed, displaying error state.
   */
  failTask(taskId: string, error: string, action?: ToastAction, detail?: string) {
    const msg = this.messages.find((m) => m.task?.taskId === taskId);
    if (!msg || !msg.task) {
      this.add("tasks", { text: error, variant: "error", action, detail });
      return;
    }
    msg.task = {
      ...msg.task,
      status: "failed",
      error,
    };
    msg.text = error;
    msg.detail = detail;
    msg.action = action;
    msg.requestedDurationMs = undefined;
    this.messages = [...this.messages];
    this.applyPolicy(msg);
  }

  isTaskActive(taskId: string): boolean {
    const msg = this.messages.find((m) => m.task?.taskId === taskId);
    return msg?.task?.status === "running";
  }

  dismissTask(taskId: string) {
    const msg = this.messages.find((m) => m.task?.taskId === taskId);
    if (msg) {
      this.dismiss(msg.id);
    }
  }

  /** Show an "Action confirmations" notification; other types go through `channel()`. */
  show(...args: Parameters<ToastChannel["show"]>) {
    return this.confirmations.show(...args);
  }

  /** An error notification; `detail` is only copied. See `showError` in `utils/actionError`. */
  error(text: string, detail?: string, action?: ToastAction) {
    return this.confirmations.error(text, detail, action);
  }

  /** Show the welcome on first launch or the note after an update, with the icon that suits it. */
  celebrate(text: string, icon: MilestoneIcon, url?: string) {
    return this.add("celebrations", { text, variant: "milestone", url, milestoneIcon: icon });
  }

  /** Update an already-shown toast's text/variant in place, without a new entry. */
  update(id: number, text: string, variant?: ToastVariant) {
    const msg = this.messages.find((m) => m.id === id);
    if (!msg) return;
    msg.text = text;
    if (variant && variant !== msg.variant) {
      msg.variant = variant;
      // Becoming an error or warning lifts the preference; leaving one restores it.
      this.applyPolicy(msg);
    }
  }

  private paused = false;

  /**
   * Suppresses all new notifications (and clears any currently visible ones) while paused.
   * Used by automated capture runs so background tasks (e.g. OneDrive sync) never land in frames.
   */
  setPaused(paused: boolean) {
    this.paused = paused;
    if (paused) {
      for (const msg of [...this.messages]) this.dismiss(msg.id);
    }
  }

  /** The user closing a toast, as opposed to `dismiss` doing it for them. */
  close(id: number) {
    this.messages.find((m) => m.id === id)?.onClose?.();
    this.dismiss(id);
  }

  dismiss(id: number) {
    this.clearTimer(id);
    this.messages = this.messages.filter((m) => m.id !== id);
  }

  /** An "Action confirmations" batch toast; see `ToastChannel.startBatch`. */
  startBatch(...args: Parameters<ToastChannel["startBatch"]>) {
    return this.confirmations.startBatch(...args);
  }

  /** Update the text/variant of an active batch toast without resetting its lifetime. */
  updateBatch(id: number, text: string, variant?: ToastVariant) {
    this.update(id, text, variant);
  }

  /** Finish an "Action confirmations" batch toast; see `ToastChannel.finishBatch`. */
  finishBatch(...args: Parameters<ToastChannel["finishBatch"]>) {
    this.confirmations.finishBatch(...args);
  }

  /**
   * Add a toast of `type`, unless the user turned that type off. Always returns an id;
   * a suppressed toast's id simply matches nothing, so later `update`/`dismiss` calls
   * on it are no-ops and callers never need to know it was suppressed.
   */
  private add(
    type: NotificationType,
    fields: Omit<ToastMessage, "id" | "type" | "autoDismisses" | "requestedDurationMs">,
    durationMs?: number,
  ): number {
    const id = this.nextId++;
    const msg: ToastMessage = {
      ...fields,
      id,
      type,
      autoDismisses: false,
      requestedDurationMs: durationMs,
    };
    if (this.isSuppressed(msg)) return id;
    this.messages.push(msg);
    // Apply to the reactive proxy, so the component sees `autoDismisses` change.
    this.applyPolicy(this.messages[this.messages.length - 1]);
    return id;
  }

  /** Re-apply preferences to every toast on screen, e.g. after a preference change. */
  private applyPreferences() {
    for (const msg of this.messages.filter((m) => this.isSuppressed(m))) {
      this.dismiss(msg.id);
    }
    for (const msg of this.messages) this.applyPolicy(msg);
  }

  private isSuppressed(msg: ToastMessage): boolean {
    if (this.paused) return true;
    return followsPreferences(msg) && this.preferenceFor(msg.type) === "off";
  }

  /** (Re)start or clear `msg`'s dismiss timer from its requested lifetime and its type's preference. */
  private applyPolicy(msg: ToastMessage) {
    const durationMs = this.effectiveDurationMs(msg);
    this.clearTimer(msg.id);
    msg.autoDismisses = durationMs !== undefined;
    if (durationMs !== undefined) {
      this.timers.set(
        msg.id,
        setTimeout(() => this.dismiss(msg.id), durationMs),
      );
    }
  }

  /** How long `msg` stays on screen, in ms; `undefined` means until the user dismisses it. */
  private effectiveDurationMs(msg: ToastMessage): number | undefined {
    const requested =
      msg.requestedDurationMs && msg.requestedDurationMs > 0 ? msg.requestedDurationMs : undefined;
    if (!followsPreferences(msg)) return requested;
    switch (this.preferenceFor(msg.type)) {
      case "high":
        return undefined;
      case "low":
        return msg.task?.status === "running" ? undefined : (requested ?? TOAST_DURATION_MS);
      default:
        return requested;
    }
  }

  private clearTimer(id: number) {
    const timer = this.timers.get(id);
    if (timer) clearTimeout(timer);
    this.timers.delete(id);
  }
}

/**
 * Whether the user's preference for `msg`'s type applies to it (and so can be changed
 * from the toast). Errors, warnings, failed tasks and the store's own notices always
 * show as the caller asked.
 */
export function followsPreferences(msg: ToastMessage): boolean {
  return !(
    msg.isSystemNotice === true ||
    msg.variant === "error" ||
    msg.variant === "warning" ||
    msg.task?.status === "failed"
  );
}

/**
 * Read a saved per-type map (preferences or batching waits), keeping only entries whose
 * type is in `types` and whose value is in `values`; anything else means "not set".
 */
function parseTypeMap<V>(
  raw: string | undefined,
  types: readonly NotificationType[],
  values: readonly V[],
): Partial<Record<NotificationType, V>> {
  if (!raw) return {};
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return {};
  }
  if (!parsed || typeof parsed !== "object") return {};
  const result: Partial<Record<NotificationType, V>> = {};
  for (const [type, value] of Object.entries(parsed)) {
    if (types.includes(type as NotificationType) && values.includes(value as V)) {
      result[type as NotificationType] = value as V;
    }
  }
  return result;
}

export const toastStore = new ToastStore();
