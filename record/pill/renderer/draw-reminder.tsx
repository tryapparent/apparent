import { useCallback, useRef, useState, type FocusEvent } from "react";
import { Button } from "@apparent/ui/button";
import { Keycap } from "@apparent/ui/keycap";
import { X } from "lucide-react";

export function DrawReminder({ duration }: { duration: number }) {
  const [dismissed, setDismissed] = useState(false);
  const timing = useRef({
    remaining: duration,
    startedAt: 0,
    timeout: undefined as number | undefined,
    hovered: false,
    focused: false,
  });

  const pause = useCallback(() => {
    const state = timing.current;
    if (state.timeout === undefined) return;
    window.clearTimeout(state.timeout);
    state.timeout = undefined;
    state.remaining = Math.max(
      0,
      state.remaining - (performance.now() - state.startedAt),
    );
  }, []);

  const resume = useCallback(() => {
    const state = timing.current;
    if (state.hovered || state.focused || state.timeout !== undefined) return;
    state.startedAt = performance.now();
    state.timeout = window.setTimeout(() => {
      state.timeout = undefined;
      setDismissed(true);
    }, state.remaining);
  }, []);

  const attach = useCallback(
    (element: HTMLElement | null) => {
      if (!element) return;
      resume();
      return pause;
    },
    [resume, pause],
  );

  function dismiss(event: { currentTarget: HTMLElement }) {
    const tip = event.currentTarget.closest(".pill-draw-reminder");
    if (tip?.contains(document.activeElement)) {
      tip
        .closest("main")
        ?.querySelector<HTMLButtonElement>(".pill-stop")
        ?.focus();
    }
    setDismissed(true);
  }

  function leaveFocus(event: FocusEvent<HTMLElement>) {
    if (event.currentTarget.contains(event.relatedTarget)) return;
    timing.current.focused = false;
    resume();
  }

  if (dismissed) return null;
  return (
    <section
      ref={attach}
      className="pill-draw-reminder"
      aria-labelledby="pill-draw-title"
      onPointerEnter={() => {
        timing.current.hovered = true;
        pause();
      }}
      onPointerLeave={() => {
        timing.current.hovered = false;
        resume();
      }}
      onFocus={() => {
        timing.current.focused = true;
        pause();
      }}
      onBlur={leaveFocus}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.stopPropagation();
        dismiss(event);
      }}
    >
      <header>
        <h2 id="pill-draw-title">Draw on your screen</h2>
        <Button
          variant="ghost"
          size="icon"
          aria-label="Dismiss drawing reminder"
          onClick={dismiss}
        >
          <X aria-hidden="true" />
        </Button>
      </header>
      <figure aria-hidden="true">
        <span className="pill-draw-key">
          <Keycap pressed>⇧ Shift</Keycap>
        </span>
        <svg viewBox="0 0 126 52" width="126" height="52" fill="none">
          <path
            className="pill-draw-ink"
            d="M5 40C24 42 31 14 49 13c19-1 21 27 40 24 8-1 13-5 18-11"
          />
          <path className="pill-draw-pen" d="m107 26 3-10 10-10 5 5-10 10z" />
          <path className="pill-draw-seam" d="m110 16 5 5m2-12 5 5" />
        </svg>
      </figure>
      <p role="status">
        Hold <strong>Shift</strong> and move your pointer.
      </p>
    </section>
  );
}
