type Point = { x: number; y: number };
type Bounds = Point & { width: number; height: number };
type BoundsWindow = {
  getBounds(): Bounds;
  setBounds(bounds: Bounds): void;
  getMinimumSize(): number[];
  isFocused(): boolean;
};
type BridgeEvent = { sender: unknown; senderFrame: { url: string } | null };

export const settingsResizeEdges = [
  "n",
  "ne",
  "e",
  "se",
  "s",
  "sw",
  "w",
  "nw",
] as const;

export function settingsWindowGesturesEnabled(
  platform: string,
  x11: boolean,
  hyprland: string | undefined,
) {
  return platform === "linux" && x11 && Boolean(hyprland);
}

export function settingsWindowGestures(
  window: BoundsWindow,
  cursor: () => Point,
) {
  let gesture:
    | { target: string; pointer: Point; last: Point; bounds: Bounds }
    | undefined;

  return (action: unknown) => {
    if (action === "finish" || !window.isFocused()) {
      gesture = undefined;
      return;
    }
    if (
      action === "move" ||
      settingsResizeEdges.some((edge) => edge === action)
    ) {
      const point = cursor();
      gesture = {
        target: String(action),
        pointer: point,
        last: point,
        bounds: window.getBounds(),
      };
      return;
    }
    if (action !== "update" || !gesture) return;

    const { target, pointer, bounds } = gesture;
    const point = cursor();
    if (point.x === gesture.last.x && point.y === gesture.last.y) return;
    gesture.last = point;
    const dx = point.x - pointer.x;
    const dy = point.y - pointer.y;
    if (target === "move") {
      window.setBounds({ ...bounds, x: bounds.x + dx, y: bounds.y + dy });
      return;
    }
    const [minWidth, minHeight] = window.getMinimumSize();
    const west = target.includes("w");
    const north = target.includes("n");
    const width = Math.max(
      minWidth,
      bounds.width + (west ? -dx : target.includes("e") ? dx : 0),
    );
    const height = Math.max(
      minHeight,
      bounds.height + (north ? -dy : target.includes("s") ? dy : 0),
    );
    window.setBounds({
      x: west ? bounds.x + bounds.width - width : bounds.x,
      y: north ? bounds.y + bounds.height - height : bounds.y,
      width,
      height,
    });
  };
}

export function settingsWindowOptions(platform: string) {
  return {
    width: 740,
    height: 580,
    useContentSize: true,
    minWidth: 320,
    minHeight: 265,
    maximizable: false,
    fullscreenable: false,
    ...(platform === "linux"
      ? {
          type: "dialog" as const,
          titleBarStyle: "hidden" as const,
          titleBarOverlay: { height: 28 },
        }
      : {}),
    ...(platform === "darwin"
      ? { titleBarStyle: "hiddenInset" as const, acceptFirstMouse: true }
      : {}),
  };
}

export function validateSettingsEvent(
  window: { isDestroyed(): boolean; webContents: { mainFrame: unknown } },
  event: BridgeEvent,
  url: string,
  args: unknown[],
) {
  if (
    window.isDestroyed() ||
    event.sender !== window.webContents ||
    event.senderFrame !== window.webContents.mainFrame ||
    event.senderFrame?.url !== url ||
    args.length !== 0
  )
    throw new Error("Forbidden bridge request");
}

export function bindSettingsWindow(
  ipc: {
    handle(
      channel: string,
      handler: (event: BridgeEvent, ...args: unknown[]) => unknown,
    ): void;
  },
  validate: (event: BridgeEvent, args: unknown[]) => void,
  options: {
    settings: boolean;
    route: () => string | undefined;
    mounted: () => unknown;
    painted: () => unknown;
    gesture?: {
      window: BoundsWindow & { on(event: "blur", callback: () => void): void };
      cursor: () => Point;
    };
  },
) {
  const bind = (
    name: string,
    handle: () => unknown,
    unavailable = "Unavailable outside Settings",
  ) => {
    ipc.handle(`apparent:${name}`, (event, ...args) => {
      validate(event, args);
      if (!options.settings) throw new Error(unavailable);
      return handle();
    });
  };
  bind("settings-mounted", options.mounted);
  bind("settings-frame-ready", options.painted);
  bind(
    "settings-route",
    options.route,
    "Unavailable outside the shared Settings shell",
  );
  if (options.gesture) {
    const { window, cursor } = options.gesture;
    const update = settingsWindowGestures(window, cursor);
    window.on("blur", () => update("finish"));
    ipc.handle(
      "apparent:settings-window-gesture",
      (event, action, ...extra) => {
        validate(event, extra);
        update(action);
      },
    );
  }
}
