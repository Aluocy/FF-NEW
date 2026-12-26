export type Lane = 'company' | 'home';

export type Note = {
  id: number;
  day: string;
  lane: Lane;
  text: string;
  done: boolean;
  pinned: boolean;
  updatedAt?: number;
};

export type Board = {
  notes: Note[];
  recent: { day: string; total: number; pending: number }[];
  earlier: Note[];
  earlierTotal: number;
};

export type Change =
  | { kind: 'add'; day: string; lane: Lane; text: string }
  | { kind: 'edit'; id: number; text: string }
  | { kind: 'setDone'; id: number; done: boolean }
  | { kind: 'setPinned'; id: number; pinned: boolean }
  | { kind: 'moveForward'; id: number; day: string }
  | { kind: 'delete'; id: number }
  | { kind: 'reorder'; id:number; target:number; after:boolean }
  | { kind:'batch'; ids:number[]; operation:'delete'|'complete' };

export const NOTE_LIMIT = 2_000;

export function dateKey(date: Date) {
  const pad = (number: number) => String(number).padStart(2, '0');
  return [String(date.getFullYear()).padStart(4, '0'), pad(date.getMonth()+1), pad(date.getDate())].join('-');
}

export function localDate(day: string) {
  const [year, month, date] = day.split('-').map(Number);
  const value = new Date(2000, 0, 1, 12);
  value.setFullYear(year, month - 1, date);
  return value;
}
