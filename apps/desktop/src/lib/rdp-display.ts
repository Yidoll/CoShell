export interface RdpDisplayFrame {
  sequence: number;
  width: number;
  height: number;
  x: number;
  y: number;
  regionWidth: number;
  regionHeight: number;
  rgba: Uint8Array;
}

export type RdpPointerButton = 0 | 1 | 2;

export type RdpDisplayInput =
  | { type: 'key'; code: string; pressed: boolean }
  | { type: 'pointerMove'; x: number; y: number }
  | { type: 'pointerButton'; x: number; y: number; button: RdpPointerButton; pressed: boolean }
  | { type: 'wheel'; x: number; y: number; deltaX: number; deltaY: number };
