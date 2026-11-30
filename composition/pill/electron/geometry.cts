function measureContents(contents, limit, reserve, room) {
  return contents.executeJavaScript(`(() => {
   document.documentElement.style.setProperty('--pill-limit', '${limit}px');
   const element=document.querySelector('main');if (!element) return null;
   const drawReminder=document.querySelector('.pill-draw-reminder');
   const reserve=drawReminder?0:${reserve};
   if (reserve !== null && element.dataset.phase==='recording')
     document.documentElement.style.setProperty('--pill-recording-reserve', reserve+'px');
   const rowElement=element.dataset.phase==='recording'?document.querySelector('.pill-row'):null;
   const below=element.getBoundingClientRect().height-(rowElement?.offsetTop??0);
   const reminderHeight=drawReminder?.getBoundingClientRect().height??0;
   const {above,below:roomBelow}=${JSON.stringify(room ?? {})};
   const surface=document.querySelector('.pill-surface');
   const belowHeight=(surface?.getBoundingClientRect().height??below)+reminderHeight+8;
   element.toggleAttribute('data-draw-above',!!drawReminder && belowHeight>roomBelow && reminderHeight+8<=above);
   const rect=element.getBoundingClientRect();
   const extended = document.querySelector('.pill[data-live=true],.pill-background-layer');
   const row=element.dataset.phase==='recording'?document.querySelector('.pill-row')?.getBoundingClientRect():null;
   const notes=row?document.querySelector('.pill-notes-layer')?.getBoundingClientRect():null;
   const completion = document.querySelector('.pill-completion-notification');
   const selector = extended || drawReminder ? '.pill-row,.live-caption,.pill-notes-layer,.pill-background-layer,.pill-background-detail,.pill-draw-reminder' : '.pill:has(.pill-completion-notification) .pill-row,.destination-assembly,.destination-notification,.public-share-confirmation';
   const regions=extended || drawReminder || completion || document.querySelector('.destination-assembly')?[...document.querySelectorAll(selector)].map(element=>{
     const r=element.getBoundingClientRect(),style=getComputedStyle(element);
     return {x:r.x-rect.x,y:r.y-rect.y,width:r.width,height:r.height,radius:parseFloat(style.borderTopLeftRadius)||0,rightRadius:parseFloat(style.borderTopRightRadius)||0};
   }):[];
   const recordingCenter=row?(row.left+row.right)/2-rect.left:null;
   const recordingAnchor=row?(row.left+(notes?.right??row.right))/2-rect.left:null;
   const recordingTop=row?row.top-rect.top:0;
   return {recordingCenter,recordingAnchor,recordingTop,reserve,width:Math.ceil(rect.width),height:Math.ceil(rect.height),revision:Number(element.dataset.revision),regions};
 })()`);
}
function workAreaPlacement(
  screen,
  linux,
  point,
  bounds,
  anchorOffset,
  visibleWidth,
  topOffset,
) {
  const physical = { x: Math.round(point[0]), y: Math.round(point[1]) };
  const anchor = linux ? screen.screenToDipPoint(physical) : physical;
  const area = screen.getDisplayNearestPoint(anchor).workArea;
  return {
    x: Math.round(
      area.x +
        area.width / 2 -
        (anchorOffset ?? (visibleWidth || bounds.width) / 2),
    ),
    y: area.y + 34 - topOffset,
  };
}
function recordingFrame(screen, linux, bounds) {
  const origin = linux
    ? screen.dipToScreenPoint({ x: bounds.x, y: bounds.y })
    : bounds;
  const scale = linux ? screen.getDisplayMatching(bounds).scaleFactor : 1;
  return [origin.x, origin.y, bounds.width * scale, bounds.height * scale];
}
function measureRecording(window, area, phase, noteCount, hyprland, topOffset) {
  const reserve =
    phase === "recording" ? (!hyprland && noteCount === 0 ? 72 : 0) : null;
  const rowY = window.getBounds().y + topOffset;
  return measureContents(window.webContents, area.width, reserve, {
    above: rowY - area.y,
    below: area.y + area.height - rowY,
  });
}
Object.assign(module.exports, {
  workAreaPlacement,
  recordingFrame,
  measureRecording,
  measureContents,
});
