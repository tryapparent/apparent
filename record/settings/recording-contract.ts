import type { PreferenceValues } from "../../shared/settings/preference-ids.ts";
export type Choice = { id: string; title: string; enabled: boolean };

export type RecordingState = {
  platform: "linux" | "macos";
  microphone: {
    selected: string;
    value: string;
    options: Choice[];
    note: string | null;
    meter: string | null;
  };
  transcriber: {
    engine: "apple" | "hex" | "command";
    hexTitle: string;
    hexEnabled: boolean;
    language: string;
    appleLocale: string;
    models: { id: string; title: string; chosen: boolean }[];
    command: string | null;
  };
  speech: {
    state: string;
    locale?: string;
    locales?: string[];
    engine?: string;
    progress: number;
    error?: string;
  };
  playback: { enabled: boolean; level: number } | null;
  context: {
    enabled: boolean;
    access: "enabled" | "approval_required" | "disabled" | "unavailable" | null;
  };
  mediaWarnings: string[];
};

export type RecordingChange = {
  [K in keyof RecordingValues]: { key: K; value: RecordingValues[K] };
}[keyof RecordingValues];

type RecordingValues = {
  microphone: string;
  agentContext: PreferenceValues["labs.agentContext"];
  contextAccessibility: true;
  transcriber: PreferenceValues["recording.transcriber"];
  appleLocale: PreferenceValues["recording.appleLocale"];
  hexModel: PreferenceValues["recording.hexModel"];
  hexLanguage: PreferenceValues["recording.hexLanguage"];
  lowerPlayback: PreferenceValues["recording.lowerPlayback"];
  playbackLevel: PreferenceValues["recording.playbackLevel"];
};

export type VideoExportOutcome =
  | "saved"
  | "cancelled"
  | "no-capture"
  | "busy"
  | "failed";

export interface RecordingBridge {
  exportVideo(): Promise<VideoExportOutcome>;
  read(): Promise<RecordingState | undefined>;
  subscribe(listener: (state: RecordingState) => void): () => void;
  subscribeLevel(listener: (level: number) => void): () => void;
  setMeterVisible(visible: boolean): Promise<void>;
  save(change: RecordingChange): Promise<void>;
}
