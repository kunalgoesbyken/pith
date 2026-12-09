export type ReplayEvent = { type?: string; ghost?: string; tab?: boolean };

export type Replay = {
  app: string;
  note?: string;
  icon: string;
  lang: string;
  title: string;
  text: string;
  keys: number;
  kept: number;
  events: ReplayEvent[];
};

export type Frame = { written: string; ghost: string; keys: number; tabs: number; last: string };

export const empty: Frame = { written: '', ghost: '', keys: 0, tabs: 0, last: '' };

export const apply = (frame: Frame, event: ReplayEvent): Frame => {
  if (event.ghost !== undefined) return { ...frame, ghost: event.ghost, last: '' };
  if (event.tab) return { written: frame.written + frame.ghost, ghost: '', keys: frame.keys + 1, tabs: frame.tabs + 1, last: frame.ghost };
  let { written, ghost, keys } = frame;
  for (const char of event.type ?? '') {
    written += char;
    keys += 1;
    ghost = ghost.startsWith(char) ? ghost.slice(char.length) : '';
  }
  return { written, ghost, keys, tabs: frame.tabs, last: '' };
};

export const poster = (replay: Replay): Frame => {
  const lastTab = replay.events.findLastIndex((event) => event.tab);
  return replay.events.slice(0, lastTab).reduce(apply, empty);
};

export const saved = (frame: Frame): string => `${Math.round((1 - frame.keys / Math.max(frame.written.length, 1)) * 100)}%`;

export const summary = (replay: Replay): string => `${replay.app}${replay.note ? `, ${replay.note}` : ''}: ${[...replay.text].length} letters written with ${replay.keys} key presses. ${replay.kept} suggestions kept with Tab.`;
