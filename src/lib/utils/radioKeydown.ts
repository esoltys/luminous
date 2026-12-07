/**
 * Handles RTL-aware roving-focus arrow/Home/End keyboard navigation for a `role="radiogroup"`.
 * Skips disabled options and wraps around on ArrowUp/ArrowDown/ArrowLeft/ArrowRight.
 */
export function handleRadioGroupKeydown<T>(
  e: KeyboardEvent & { currentTarget: HTMLButtonElement },
  index: number,
  options: readonly { value: T; disabled?: boolean }[],
  groupDisabled: boolean,
  onSelect: (value: T) => void,
  focusIndex: (targetIndex: number) => void,
): void {
  const isRtl =
    typeof getComputedStyle === "function" && getComputedStyle(e.currentTarget).direction === "rtl";
  const nextKey = isRtl ? "ArrowLeft" : "ArrowRight";
  const prevKey = isRtl ? "ArrowRight" : "ArrowLeft";

  let step = 0;
  let targetIndex = -1;

  if (e.key === "ArrowDown" || e.key === nextKey) {
    step = 1;
  } else if (e.key === "ArrowUp" || e.key === prevKey) {
    step = -1;
  } else if (e.key === "Home") {
    targetIndex = options.findIndex((o) => !groupDisabled && !o.disabled);
  } else if (e.key === "End") {
    for (let i = options.length - 1; i >= 0; i--) {
      if (!groupDisabled && !options[i].disabled) {
        targetIndex = i;
        break;
      }
    }
  } else {
    return;
  }

  e.preventDefault();

  if (step !== 0 && options.length > 0) {
    for (let offset = 1; offset <= options.length; offset++) {
      const candidate = (index + step * offset + options.length) % options.length;
      if (!groupDisabled && !options[candidate].disabled) {
        targetIndex = candidate;
        break;
      }
    }
  }

  if (targetIndex >= 0) {
    onSelect(options[targetIndex].value);
    focusIndex(targetIndex);
  }
}
