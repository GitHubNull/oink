import { CARD_W, GAP } from './geometry';

/** Card positions live only in this canvas (never the main arrangement) and survive closing the cover. */
const positions = new Map<string, { x: number; y: number }>();

export function ensurePositions(ids: string[]): void {
  let nextX = 0;
  for (const p of positions.values()) nextX = Math.max(nextX, p.x + CARD_W + GAP);
  for (const id of ids) {
    if (!positions.has(id)) { positions.set(id, { x: nextX, y: 0 }); nextX += CARD_W + GAP; }
  }
}

export function cardPosition(id: string): { x: number; y: number } {
  return positions.get(id) ?? { x: 0, y: 0 };
}

export function setCardPosition(id: string, x: number, y: number): void {
  positions.set(id, { x, y });
}

/** Tests only. */
export function resetIoSession(): void {
  positions.clear();
}
