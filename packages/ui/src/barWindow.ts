import {
  currentMonitor,
  getCurrentWindow,
  LogicalPosition,
  primaryMonitor,
} from "@tauri-apps/api/window";

const bottomMargin = 72;

const bottomCentre = async () => {
  const bar = getCurrentWindow();
  const monitor = (await currentMonitor()) ?? (await primaryMonitor());
  if (!monitor) return undefined;
  const scale = monitor.scaleFactor;
  const size = (await bar.outerSize()).toLogical(scale);
  const origin = monitor.workArea.position.toLogical(scale);
  const extent = monitor.workArea.size.toLogical(scale);
  return new LogicalPosition(
    origin.x + (extent.width - size.width) / 2,
    origin.y + extent.height - size.height - bottomMargin,
  );
};

export const showBar = async () => {
  const bar = getCurrentWindow();
  const position = await bottomCentre();
  if (position) await bar.setPosition(position);
  await bar.setIgnoreCursorEvents(true);
  await bar.show();
};

export const hideBar = () => getCurrentWindow().hide();
