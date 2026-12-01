export type PillView = {
  transcript?: import("../../transcription/src/policy").Preview | null;
  revision: number;
  phase: "hidden" | "selecting" | "recording" | "processing" | "completed";
  clock: string;
  label: string;
  warning: string | null;
  micWarning?: string | null;
  notice: string | null;
  noteTip?: string | null;
  drawTipMs?: number | null;
  reducedMotion: boolean;
  draggable: boolean;
  inputWaveform: number[] | null;
  noteCount: number;
  copyFailed?: boolean;
  shareIndicator?: import("../presentation").ShareIndicator;
  actions: {
    id: string;
    label: string;
    enabled: boolean;
    selected: boolean;
    primary: boolean;
  }[];
};
